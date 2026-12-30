//! 宿主状态与效果执行：FrameApp 字段、核心效果分发、回复与自启落地。

use super::*;
use moe_frame::loading::DisplayImage;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeGesture {
    Move,
    Resize,
}
/// 一张还没上屏的轮播图，复用管线的传入槽。
pub(crate) struct HeldAutoplay {
    image: DisplayImage,
    viewport: Option<PendingViewportSize>,
}

/// 下发 `ViewportCommand::InnerSize` 后等待 Win32 侧观测到新外框尺寸的保护期超时（毫秒）。
pub(crate) const PENDING_DOCK_RESIZE_TIMEOUT_MS: u64 = 250;

/// 已下发内尺寸请求但尚未在 Win32 侧观测到新物理尺寸时的保护状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PendingDockResize {
    pub(crate) pre_size: [i32; 2],
    pub(crate) deadline_ms: u64,
}

/// 贴边停靠宿主运行时状态（收拢全局模式、启动入队与防回声保护期）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EdgeDockRuntime {
    /// 贴边停靠全局模式（贴边停靠专题工单 01）：启动自 HostInit 读入，
    /// 激活期间窗口吸附自动休眠、单相框按物理像素 0px 贴紧工作区边缘。
    pub(crate) mode: moe_frame::edge_dock::EdgeDock,
    /// 启动后是否已完成首次可见贴边停靠落位。
    pub(crate) startup_applied: bool,
    /// 启动首帧首次贴边停靠落位时是否直接排入所在屏队尾（新开相框为 true）。
    pub(crate) append_on_startup: bool,
    /// 是否已执行过至少一轮全局同步轮询：识别「HWND 尚未建立时的 Frame 1 竞态同步」。
    pub(crate) first_sync_polled: bool,
    /// 退出时是否跳过同屏补位重排（仅在「退出全部相框」发起或接收时置 true）。
    pub(crate) suppress_exit_relayout: bool,
    /// `restore_default_geometry` 执行期间抑制 `Effect::ShowFrame` 提前重排，
    /// 统一交由 `restore_default_geometry` 带着 `requested_size` 单次原子重排。
    pub(crate) suppress_show_relayout: bool,
    /// 最近一次贴边停靠同步时的物理外框尺寸（宽, 高）：区分自身尺寸
    /// 落地微调与跨进程被动移位，避免被动位移回声。
    pub(crate) last_outer_size: Option<[i32; 2]>,
    /// 已下发 `ViewportCommand::InnerSize` 但尚未在 Win32 侧观测到新尺寸时的保护期。
    pub(crate) pending_resize: Option<PendingDockResize>,
}

impl EdgeDockRuntime {
    pub(crate) fn new(mode: moe_frame::edge_dock::EdgeDock, append_on_startup: bool) -> Self {
        Self {
            mode,
            startup_applied: false,
            append_on_startup,
            first_sync_polled: false,
            suppress_exit_relayout: false,
            suppress_show_relayout: false,
            last_outer_size: None,
            pending_resize: None,
        }
    }
}

struct PendingViewportSize {
    expected: [f32; 2],
    deadline_ms: u64,
    previous_aspect: Option<f32>,
}

fn display_image_aspect(image: &DisplayImage) -> f32 {
    image.source_pixels[0] as f32 / image.source_pixels[1] as f32
}

/// 裁决指针是否位于画面区域内：真实窗口（`hwnd != 0`）下由 Win32
/// `WM_MOUSEMOVE` / `WM_MOUSELEAVE` 按系统消息时序维护的离开标志拥有否决权，
/// 无头测试（`hwnd == 0`）仅依赖 egui `hover_pos()`。
pub(crate) fn resolve_hover_inside_image(
    hwnd: isize,
    image_rect: egui::Rect,
    hover_pos: Option<egui::Pos2>,
    win32_pointer_left: bool,
) -> bool {
    let effective_left = hwnd != 0 && win32_pointer_left;
    !effective_left
        && image_rect.width() > 0.0
        && image_rect.height() > 0.0
        && hover_pos.is_some_and(|pos| image_rect.contains(pos))
}
pub(crate) struct FrameApp {
    pub(crate) core: FrameCore,
    pub(crate) sync: ConfigSync,
    pub(crate) command_tx: Sender<Command>,
    pub(crate) reply_rx: Receiver<Reply>,
    pub(crate) tray_event_rx: Receiver<tray_icon::TrayIconEvent>,
    pub(crate) menu_event_rx: Receiver<tray_icon::menu::MenuEvent>,
    pub(crate) started: bool,
    /// 首张图的纹理已上传：只用于启动耗时标记，不参与行为。
    pub(crate) first_image_marked: bool,
    pub(crate) texture: Option<egui::TextureHandle>,
    /// 与 `texture` 严格配对缓存的磁盘文件字节数；缺失时为 `None`。
    pub(crate) texture_file_size: Option<u64>,
    /// 加载完成、等待核心完成显示提交的目标纹理。
    pub(crate) incoming: Option<egui::TextureHandle>,
    /// 与 `incoming` 严格配对缓存的磁盘文件字节数；缺失时为 `None`。
    pub(crate) incoming_file_size: Option<u64>,
    /// 窗口尺寸未就绪时暂存自动加载的图，尚未上传或提交显示。
    pub(crate) held_autoplay: Option<HeldAutoplay>,
    /// 在飞的宿主转场（切换动画专题工单 02）：核心发出
    /// `StartTransition` 时置位，宿主按墙钟绘制新旧两图，到期
    /// 回送完成时才把 `incoming` 转正；None 表示无转场。
    pub(crate) transition: Option<transition::HostTransition>,
    /// Win32 窗口句柄：只用于取当前屏工作区（egui 不提供工作区/原点）。
    pub(crate) hwnd: isize,
    /// 本次左键按下时窗口的外框位置：右键取消拖动时回滚到这里（工单 15）。
    pub(crate) press_window_pos: Option<egui::Pos2>,
    /// 原生拖动/缩放已开始：Windows 的模态移动循环里 egui 收不到指针状态，
    /// 用它把循环结束后的最终位置/尺寸当作一次用户操作交给几何机。
    pub(crate) native_gesture: Option<NativeGesture>,
    /// 托盘（工单 17）：首帧懒建（须在事件循环内建）；建失败为 None，相框照常。
    pub(crate) tray: Option<TrayHandles>,
    pub(crate) tray_tried: bool,
    /// 上次同步到托盘菜单的（可见性、播放中）状态：None 表示尚未同步，
    /// 首帧从核心现读一次，之后只在变化时改文案。
    pub(crate) tray_state: Option<(bool, bool)>,
    /// 已明确选择退出（工单 17）：关闭请求不再拦截，托盘图标先行移除。
    pub(crate) exiting: bool,
    /// 设置窗（工单 18）：是否打开、打开时是否已定位到屏幕中央。
    pub(crate) settings_open: bool,
    pub(crate) settings_positioned: bool,
    /// 显示数据管线（architecture-deepening 工单 01）：显示数据的记账、
    /// 转正、过期判定与刷新决策都在库 display_data 里；纹理句柄归宿主，
    /// 按它的当前/传入槽位对应持有。
    pub(crate) pipeline: DisplayPipeline,
    /// 治愈保活截止（宿主毫秒时钟）：当前图口径过期且目标刚变化时，
    /// 帧尾在此之前保持 50ms 唤醒，让管线的停稳计时与刷新回送不依赖
    /// 外部唤醒（失焦切换模糊修复，.scratch/blur-heal 工单 01）。
    /// 0 表示未激活。
    pub(crate) heal_repaint_until_ms: u64,
    /// 已为哪个过期目标设过保活：同一目标只设一次，防止刷新失败后
    /// 保活被每帧无限延长。
    pub(crate) stale_target_seen: Option<[u32; 2]>,
    /// 窗口几何状态机（工单 20 的生命周期，architecture-deepening
    /// 工单 05 起归库 window_geom）：宿主每帧喂观察、执行命令，几何
    /// 落盘经 config_sync，退出结算经它的 exit_settle 交接。
    pub(crate) geometry: GeometryMachine,
    /// 开机自启的真实状态（工单 21）：设置窗读它渲染开关；注册表实现
    /// 经接缝注入，切换失败时状态不动（回滚）。
    pub(crate) autostart: AutostartSync,
    pub(crate) autostart_store: RegAutostartStore,
    /// 当前外观模式（V2 相框外观专题工单 01）：宿主持有，几何观察
    /// 与解码口径的四边内距经 effective_insets 给出（内置画框按画框
    /// 参数、自定义相框图按分析结果缩放、回退时按内置默认画框）；
    /// 设置窗切换时更新本字段并经 config_sync 写回。
    pub(crate) appearance: AppearanceMode,
    /// 窗口吸附全局开关的当前值（多实例吸附专题工单 02）：启动自
    /// 配置全局段经 HostInit 读入，设置窗切换时更新本字段并经
    /// config_sync 写回；WM_MOVING 子类化回调经静态镜像读同一
    /// 值（关闭时不求解、不改矩形，见 snap_subclass）。
    pub(crate) window_snap: bool,
    /// 贴边停靠宿主运行时状态（mode / 启动入队 / 防回声与生命周期抑制旗标）。
    pub(crate) dock: EdgeDockRuntime,
    /// 常用移动目录列表（图片整理专题工单 02/03）：全局共享，启动自
    /// HostInit 读入，经右键「选择其他目录…」与设置窗维护写回，多开
    /// 实例通过 `poll_global_sync` 只读热同步。
    pub(crate) move_targets: Vec<MoveTarget>,
    /// 相框底部短暂轻提示（图片整理专题工单 01/02）：默认持续 1.5 秒，
    /// 到期清除并恢复静止零重绘基线。
    pub(crate) toast: Option<image_actions::Toast>,
    /// 菜单「脱离吸附组」的出现条件（工单 06 审查修复 F5 改
    /// 定）：本窗有基座属性，或有直接从属指向本窗；由 geometry
    /// 的锚边刷新每帧更新。
    pub(crate) snap_detach_available: bool,
    /// 最近一轮派生的贴合边：喂几何机的锚边变尺寸接缝（邻居按
    /// 属性关系 + 直接接触派生，工单 06）。
    pub(crate) snap_anchor: Vec<moe_frame::snap_follow::AnchorEdge>,
    /// 本次移动手势是 Shift 拖动（拖动开始时采样）：子类化层
    /// 据此在拖动开始清本窗基座属性并独走（不带子树），且本次
    /// 拖动不记录新基座（审查修复 F2 的会话禁记）。
    pub(crate) solo_drag: bool,
    /// 本进程的实例编号（多实例吸附专题工单 01/04）：托盘 tooltip
    /// 与设置窗标题的编号来源，启动时自 HostInit 读入后不变。
    pub(crate) instance_number: u32,
    /// 全局同步轮询状态（多实例吸附专题工单 04）：纯判定在库
    /// global_sync；宿主只在既有唤醒帧上 stat 配置修改时间、变化
    /// 时经 config_sync 只读重读并应用，不新增任何唤醒。
    pub(crate) global_sync: moe_frame::global_sync::GlobalSyncState,
    /// 内置画框参数（V2 相框外观专题工单 02）：框体预设与框宽 /
    /// 卡纸宽；内置模式的内距（框宽 + 卡纸宽）与三层绘制都读它，
    /// 设置窗调整时更新本字段并经 config_sync 整组写回。
    pub(crate) frame: BuiltinFrame,
    /// 自定义相框图的已保存路径（V2 相框外观专题工单 03）：只存
    /// 路径、文件不复制；选定经 config_sync 写回。
    pub(crate) frame_art_path: Option<PathBuf>,
    /// 自定义相框图的当前分析状态（V2 相框外观专题工单 03）：
    /// 启动、每次切到自定义、选新图时经 reload_frame_art 刷新。
    pub(crate) frame_art: FrameArtHost,
    /// 设置窗会话（工单 19 的时序，architecture-deepening 工单 02 起归
    /// 库 settings_session）：草稿、基线、待结算与焦点记忆都在其中，
    /// 宿主只采样事件、渲染、执行它返回的动作。
    pub(crate) session: SettingsSession,
    /// Window level requested during this process; intentionally not persisted.
    pub(crate) window_level: egui::WindowLevel,
    /// 窗口层级守擂状态（置顶守擂工单 01）：纯判定在库 level_guard，
    /// 宿主每帧采样焦点轮询；与 window_level 同口径，会话级、不落盘。
    pub(crate) level_guard: moe_frame::level_guard::LevelGuard,
    /// 窗口实况快照状态（窗口投影工单 03）：纯判定在库
    /// window_probe，宿主在首次失焦与外观模式切换两点位记一
    /// 行 [window-probe]；与 level_guard 同口径，会话级、不落盘。
    pub(crate) window_probe: moe_frame::window_probe::WindowProbe,
    /// 悬停相对路径浮层时序状态机与最近一帧的输出快照。
    pub(crate) hover_path: moe_frame::hover_path::HoverRevealState,
    pub(crate) hover_frame: moe_frame::hover_path::HoverFrame,
    #[cfg(test)]
    pub(crate) test_open_image_sink: Option<Vec<PathBuf>>,
    pub(crate) debug_last_inner: Option<[f32; 2]>,
}
impl FrameApp {
    pub(crate) fn dispatch(&mut self, ctx: &egui::Context, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::PickFolder => {
                    let picked = rfd::FileDialog::new()
                        .set_title("选择图片文件夹")
                        .pick_folder();
                    let intent = match picked {
                        Some(folder) => Intent::FolderPicked(folder),
                        None => Intent::FolderPickCancelled,
                    };
                    let follow_up = self.core.handle(intent);
                    self.dispatch(ctx, follow_up);
                }
                Effect::SaveFolder(folder) => {
                    self.sync.save_folder(&folder);
                }
                Effect::Scan(folder) => {
                    // 新一轮扫描开始：在飞的旧加载结果从此作废；
                    self.pipeline.invalidate();
                    // 新一轮扫描开始：作废在飞加载，画面回到核心仍在显示的源图。
                    self.incoming = None;
                    self.incoming_file_size = None;
                    self.clear_held_autoplay();
                    self.pipeline.drop_incoming();
                    // 在飞转场随之取消（核心在 ScanCompleted 同步清
                    // 掉其转场状态）：新图已作废，旧图继续显示。
                    self.transition = None;
                    let _ = self.command_tx.send(Command::Scan { folder });
                }
                Effect::StartTransition {
                    to,
                    animation,
                    direction,
                    duration_ms,
                    ..
                } => {
                    // 不再秒回完成：宿主持切换动画状态按墙钟绘制，到期
                    // 由 advance_transition 回送（工单 02 骨架）。
                    self.begin_transition(ctx, to, animation, direction, duration_ms);
                }
                Effect::Load { candidates } => {
                    // 序号与在飞口径记账归显示数据管线：回送按序号裁决，
                    // 转正时当前槽记为这次加载的口径。
                    let target = self.physical_target(ctx);
                    let seq = self.pipeline.begin_load(DisplayMode::Fit, target);
                    let request = LoadRequest::product(target, DisplayMode::Fit);
                    let _ = self.command_tx.send(Command::Load {
                        seq,
                        candidates,
                        request,
                    });
                }
                Effect::Preload { path } => {
                    let key = DisplayKey {
                        path,
                        target: self.physical_target(ctx),
                        mode: DisplayMode::Fit,
                    };
                    let _ = self.command_tx.send(Command::Preload { key });
                }
                Effect::SaveInterval(secs) => {
                    self.sync.save_interval(secs);
                }
                Effect::SavePlaybackMode(mode) => {
                    self.sync.save_playback_mode(mode);
                }
                Effect::SaveAnimation(animation) => {
                    self.sync.save_animation(animation);
                }
                Effect::ClearResumeState => {
                    // 图库已空：当前图、本轮进度与历史一并清掉（工单 16）。
                    self.sync.clear_resume_state();
                }
                Effect::SaveResumeState {
                    current,
                    seen,
                    history,
                } => {
                    self.sync.save_resume_state(&current, &seen, &history);
                }
                Effect::OpenImage { path } => {
                    #[cfg(test)]
                    if let Some(sink) = &mut self.test_open_image_sink {
                        sink.push(path);
                        continue;
                    }
                    open_image(&path);
                }
                Effect::RollbackFrameDrag => {
                    if let Some(pos) = self.press_window_pos.take() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                    }
                }
                Effect::HideFrame => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    if self.dock.mode.is_active() {
                        self.relayout_edge_dock_excluding_self();
                    }
                    self.dock.pending_resize = None;
                    super::snap_subclass::clear_completed_gesture();
                    if self.hwnd != 0 {
                        super::snap_subclass::mark_pointer_left_on_hide();
                    }
                    self.reset_hover_path(now_ms(ctx));
                }
                Effect::ShowFrame => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    if self.dock.mode.is_active() {
                        self.dock.append_on_startup = false;
                        if !self.dock.suppress_show_relayout {
                            self.relayout_edge_dock_own_monitor(
                                ctx,
                                None,
                                moe_frame::edge_dock::DockOrderMode::PreserveOrder,
                            );
                        }
                        self.dock.startup_applied = true;
                        ctx.request_repaint();
                    }
                }
                Effect::RaiseFrame => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                Effect::Exit => {
                    if self.dock.mode.is_active()
                        && !self.dock.suppress_exit_relayout
                        && self.core.frame_visible()
                    {
                        self.relayout_edge_dock_excluding_self();
                    }
                    // 工单 05：退出前卸载相框窗口的子类化。
                    super::snap_subclass::uninstall(self.hwnd);
                    // 正常退出清除本实例的「在运行」标记（工单 04）：
                    // 崩溃残留不清，是自启恢复的判定依据之一。
                    self.sync.set_running_marker(false);
                    // 退出收尾归 config_sync：几何状态机交出（最近
                    // 观察值、落盘基准），shutdown 一次结清（工单 20
                    // 的退出冲刷、工单 04 的收尾职责）。
                    let (observed, saved) = self.geometry.exit_settle();
                    self.sync.shutdown(observed, saved);
                    // 明确退出（工单 17）：先摘托盘图标再关窗口，关闭请求不拦截。
                    self.exiting = true;
                    self.tray = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}
/// 自定义相框图在宿主侧的状态（V2 相框外观专题工单 03）：分析
/// 在库 frame_art（纯逻辑），宿主只持有结论、待上传像素与纹理。
pub(crate) enum FrameArtHost {
    /// 尚未选择相框图。
    NotSelected,
    /// 分析成功：像素在首帧上传为纹理后释放；绘制走九宫格。
    Loaded {
        analysis: FrameArtAnalysis,
        pixels: Option<Vec<u8>>,
        texture: Option<egui::TextureHandle>,
    },
    /// 文件缺失或分析拒绝：按内置默认画框回退（胡桃木 + 默认
    /// 宽，与用户自己的内置参数无关，spec 定案），原因在设置窗
    /// 显示、日志记一行；已保存的外观模式与路径不改，用户修好
    /// 图后切回自定义即恢复。
    Fallback { reason: String },
}

/// 相框图回退记一行到现有日志文件（与图片跳过日志同格式同文件）。
fn log_frame_art_fallback(path: &std::path::Path, reason: &str) {
    let Some(directory) = app_directory() else {
        return;
    };
    let error = moe_frame::loading::DecodeError {
        path: path.to_path_buf(),
        reason: reason.to_owned(),
    };
    let _ = moe_frame::loading::append_skip_log(&directory.join("moe_frame.log"), &[error]);
}

impl FrameApp {
    /// 清理自动轮播暂存槽并按需还原未落地前的图片比例。
    pub(crate) fn clear_held_autoplay(&mut self) {
        if let Some(viewport) = self.held_autoplay.take().and_then(|held| held.viewport) {
            self.geometry.set_image_aspect(viewport.previous_aspect);
        }
    }

    /// （重新）分析当前相框图路径：启动、每次切到自定义、选新图
    /// 三处共用。成功存分析结论待上传纹理；失败置回退并记一行
    /// 日志（不改已保存的模式与路径，不弹窗不崩溃）。
    pub(crate) fn reload_frame_art(&mut self) {
        let Some(path) = self.frame_art_path.clone() else {
            self.frame_art = FrameArtHost::NotSelected;
            return;
        };
        match moe_frame::frame_art::load_frame_art(&path) {
            Ok(loaded) => {
                self.frame_art = FrameArtHost::Loaded {
                    analysis: loaded.analysis,
                    pixels: Some(loaded.rgba),
                    texture: None,
                };
            }
            Err(reason) => {
                log_frame_art_fallback(&path, &reason);
                self.frame_art = FrameArtHost::Fallback { reason };
            }
        }
    }

    /// 当前生效外观（库 frame_layout 一次裁决）：绘制计划、生效
    /// 内距与内置绘制参数都只消费这一份结论，「自定义未生效即
    /// 回退内置默认画框」的规则不在宿主重复编码。
    pub(crate) fn effective_appearance(&self) -> EffectiveAppearance {
        effective_appearance(self.appearance, self.custom_art_active(), self.frame)
    }

    /// 当前生效的四边内距（逻辑像素）：自定义生效时为检测内距
    /// 按「窗口内宽 ÷ 相框图原宽」缩放；其余结论（极简全 0、
    /// 内置按用户参数、回退按默认参数）的内距由结论自身给出。
    pub(crate) fn effective_insets(&self, inner_width: f32) -> Insets {
        match self.effective_appearance() {
            EffectiveAppearance::CustomArt => match &self.frame_art {
                FrameArtHost::Loaded { analysis, .. } => analysis.insets_at(inner_width),
                // CustomArt 只在分析成功时裁决得出，此分支不可达。
                _ => Insets::ZERO,
            },
            effective => effective.insets(),
        }
    }

    /// 当前是否按自定义相框图绘制（模式为自定义且分析成功）。
    pub(crate) fn custom_art_active(&self) -> bool {
        self.appearance == AppearanceMode::Custom
            && matches!(self.frame_art, FrameArtHost::Loaded { .. })
    }

    /// 根据窗口矩形与生效外观计算当前画面区域（不含框体、卡纸或自定义相框图边区）。
    pub(crate) fn image_rect_for(
        &self,
        rect: egui::Rect,
        effective: EffectiveAppearance,
    ) -> egui::Rect {
        let insets = match effective {
            EffectiveAppearance::CustomArt => self.effective_insets(rect.width()),
            _ => effective.insets(),
        };
        egui::Rect::from_min_max(
            rect.min + egui::vec2(insets.left, insets.top),
            rect.max - egui::vec2(insets.right, insets.bottom),
        )
    }

    /// 当前有图显示（切换动画期间优先取目标新图）时返回用于悬停信息浮层的图片路径与文件大小；
    /// 空状态返回 None。
    pub(crate) fn hover_image_target(&self) -> Option<(PathBuf, Option<u64>)> {
        if !matches!(self.core.view(), View::Showing(_)) {
            return None;
        }
        if let Some(transition) = &self.transition {
            if self.texture.is_some() && self.incoming.is_some() {
                return Some((transition.target.clone(), self.incoming_file_size));
            }
            return None;
        }
        self.texture.as_ref()?;
        match self.core.view() {
            View::Showing(path) => Some((path, self.texture_file_size)),
            View::Empty => None,
        }
    }

    /// 当前有图显示（切换动画期间优先取目标新图）时返回用于悬停信息浮层的图片路径；
    /// 空状态返回 None。
    pub(crate) fn hover_image_path(&self) -> Option<PathBuf> {
        self.hover_image_target().map(|(path, _)| path)
    }

    /// 当前有图显示时返回相对于当前相框图库根目录的展示路径与可选文件大小；空状态返回 None。
    pub(crate) fn hover_display_info(&self) -> Option<(String, Option<u64>)> {
        let (path, file_size_bytes) = self.hover_image_target()?;
        let relative = moe_frame::hover_path::relative_display_path(
            self.core.folder().map(PathBuf::as_path),
            &path,
        );
        Some((relative, file_size_bytes))
    }

    /// 立即清零并复位悬停相对路径浮层状态。
    pub(crate) fn reset_hover_path(&mut self, now: u64) {
        self.hover_frame = self.hover_path.update(false, true, now);
    }

    /// 判断悬停相对路径浮层当前是否应立即抑制并清零隐藏：
    /// 无图空状态、相框隐藏、原生拖动/缩放手势、1.5 秒轻提示激活、或任一弹出菜单打开。
    pub(crate) fn hover_path_suppressed(&self, ctx: &egui::Context) -> bool {
        self.hover_image_path().is_none()
            || !self.core.frame_visible()
            || self.native_gesture.is_some()
            || self.toast.is_some()
            || egui::Popup::is_any_open(ctx)
    }

    /// 帧尾在右键菜单、拖动/缩放与图片文件操作之后同步抑制状态：
    /// 若本帧绘制阶段已画出浮层但随后进入抑制态，立即清零并请求重绘消除残留。
    pub(crate) fn sync_hover_path_suppression(&mut self, ctx: &egui::Context, now: u64) {
        let was_painted_visible = self.hover_frame.opacity > 0.0;
        if self.hover_path_suppressed(ctx) {
            self.reset_hover_path(now);
            if was_painted_visible {
                ctx.request_repaint();
            }
        }
    }

    /// 每帧根据指针是否落在画面区域内及当前抑制条件更新悬停相对路径浮层状态机。
    pub(crate) fn update_hover_path(
        &mut self,
        ctx: &egui::Context,
        image_rect: egui::Rect,
        now: u64,
    ) {
        let win32_left = self.hwnd != 0 && super::snap_subclass::pointer_left();
        self.update_hover_path_for(ctx, image_rect, now, win32_left);
    }

    pub(crate) fn update_hover_path_for(
        &mut self,
        ctx: &egui::Context,
        image_rect: egui::Rect,
        now: u64,
        win32_pointer_left: bool,
    ) {
        let suppressed = self.hover_path_suppressed(ctx);
        let inside = ctx.input(|input| {
            resolve_hover_inside_image(
                self.hwnd,
                image_rect,
                input.pointer.hover_pos(),
                win32_pointer_left,
            )
        });
        let inside_image = !suppressed && inside;
        self.hover_frame = self.hover_path.update(inside_image, suppressed, now);
    }

    pub(crate) fn apply_autostart(&mut self, target: bool) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let command = autostart_command(&exe);
        if let Some(value) = self
            .autostart
            .apply(&mut self.autostart_store, target, &command)
        {
            self.sync.save_autostart_mirror(value);
        }
    }
    /// 窗口吸附开关值的落地（工单 04 抽共用）：设置窗切换与全局同步
    /// 应用共用这份副作用——改当前值；关闭时清锚边与菜单条件。
    /// 写回与否由调用方决定（设置窗路径经 config_sync 写回；同步
    /// 路径只读应用、绝不写回）。工单 06 起无轮询可停摆/武装：
    /// 子类化回调读的是同一开关值的静态镜像，关闭即不求解。
    fn sync_effective_window_snap(&mut self) {
        let effective =
            moe_frame::edge_dock::effective_window_snap(self.window_snap, self.dock.mode);
        super::snap_subclass::set_enabled(effective);
        if !effective {
            self.snap_detach_available = false;
            self.snap_anchor.clear();
        }
    }

    pub(crate) fn apply_window_snap_value(&mut self, target: bool) {
        self.window_snap = target;
        self.sync_effective_window_snap();
    }

    /// 贴边停靠模式在设置窗触发方落地（ADR-0006）：先改本进程状态与
    /// 窗口吸附休眠镜像，持久化到全局配置后再原子重排全部有可见相框的
    /// 显示器，最后向全部伙伴（含隐藏窗）投递轻量唤醒消息。
    pub(crate) fn apply_edge_dock_initiator(
        &mut self,
        ctx: &egui::Context,
        target: moe_frame::edge_dock::EdgeDock,
    ) {
        self.dock.mode = target;
        self.sync_effective_window_snap();
        self.dock.pending_resize = None;
        self.dock.append_on_startup = false;
        self.sync.save_edge_dock(target);
        if self.dock.mode.is_active() {
            self.relayout_edge_dock_all_monitors(
                ctx,
                moe_frame::edge_dock::DockOrderMode::ByPosition,
            );
            self.dock.startup_applied = self.core.frame_visible();
            if self.hwnd != 0 && self.core.frame_visible() {
                // 促成下一帧及时观察原子摆位后的新外框坐标以进入防抖落盘。
                ctx.request_repaint();
            }
        } else {
            self.dock.startup_applied = false;
            self.dock.last_outer_size = None;
        }
        super::snap_enum::wake_edge_dock_partners(self.hwnd);
    }

    /// 贴边停靠模式经全局热同步只读落地（ADR-0006）：仅同步本进程模式、
    /// 吸附休眠镜像与物理尺寸基线——可见伙伴已由触发方原子摆位，绝不反向
    /// 触发回声重排、发唤醒消息或写回配置。
    pub(crate) fn apply_edge_dock_from_sync(&mut self, target: moe_frame::edge_dock::EdgeDock) {
        self.dock.mode = target;
        self.sync_effective_window_snap();
        self.dock.pending_resize = None;
        self.dock.append_on_startup = false;
        if self.dock.mode.is_active() {
            self.dock.startup_applied = self.core.frame_visible();
            self.dock.last_outer_size = if self.core.frame_visible() && self.hwnd != 0 {
                super::snap_enum::partner_rect_physical(self.hwnd as u64)
                    .map(|rect| [rect.width().round() as i32, rect.height().round() as i32])
            } else {
                None
            };
        } else {
            self.dock.startup_applied = false;
            self.dock.last_outer_size = None;
        }
    }

    /// 全局同步一轮（多实例吸附专题工单 04）：在既有唤醒帧上被调
    /// 用——stat 配置修改时间，未变即返回；变了才经 config_sync 只
    /// 读重读，全局段确有变化时只应用宿主 / 核心持有的那部分（外
    /// 观、内置画框、相框图、窗口吸附开关、播放模式 / 间隔 / 动画）。
    /// 核心三项经既有意图改值，但其 Save 系列效果被滤除：同步只读
    /// 应用、绝不触发写回（对方已经写过了）。实例段不碰。
    pub(crate) fn poll_global_sync(&mut self, ctx: &egui::Context, now: u64) {
        let is_first_sync = !self.dock.first_sync_polled;
        self.dock.first_sync_polled = true;
        let mtime = std::fs::metadata(self.sync.config_path())
            .and_then(|meta| meta.modified())
            .ok();
        if !self.global_sync.mtime_changed(mtime) {
            return;
        }
        let reloaded = self.sync.reload_globals();
        let Some(globals) = self.global_sync.apply_reloaded(reloaded) else {
            return;
        };
        if globals.appearance != self.appearance {
            self.appearance = globals.appearance;
            if globals.appearance == AppearanceMode::Custom {
                self.reload_frame_art();
            }
        }
        if globals.frame != self.frame {
            self.frame = globals.frame;
        }
        let frame_art = globals.frame_art.as_ref().map(PathBuf::from);
        if frame_art != self.frame_art_path {
            self.frame_art_path = frame_art;
            self.reload_frame_art();
        }
        if globals.window_snap != self.window_snap {
            self.apply_window_snap_value(globals.window_snap);
        }
        if globals.edge_dock != self.dock.mode {
            // 若在首帧启动尚未落位且 HWND 创建前错过了触发方的原子重排，
            // 首轮同步切入激活态时保留 startup_applied = false 并唤醒下一帧完成首次落位。
            let needs_startup_dock =
                is_first_sync && !self.dock.startup_applied && globals.edge_dock.is_active();
            self.apply_edge_dock_from_sync(globals.edge_dock);
            if needs_startup_dock {
                self.dock.startup_applied = false;
                self.dock.last_outer_size = None;
                if self.core.frame_visible() {
                    ctx.request_repaint();
                }
            }
        }
        if globals.move_targets != self.move_targets {
            self.move_targets = globals.move_targets;
        }
        // 核心播放三项：意图会回 Save 效果，同步路径逐项滤除后分发
        // （间隔的截止重计等行为副作用保留，只是不落盘）。
        let mut effects = Vec::new();
        if globals.mode != self.core.playback_mode() {
            effects.extend(self.core.handle(Intent::PlaybackModeSelected(globals.mode)));
        }
        if globals.interval_secs != self.core.interval_secs() {
            effects.extend(self.core.handle(Intent::IntervalSelected {
                secs: globals.interval_secs,
                now_ms: now,
            }));
        }
        if globals.animation != self.core.animation() {
            effects.extend(
                self.core
                    .handle(Intent::AnimationSelected(globals.animation)),
            );
        }
        effects.retain(|effect| {
            !matches!(
                effect,
                Effect::SaveInterval(_) | Effect::SavePlaybackMode(_) | Effect::SaveAnimation(_)
            )
        });
        self.dispatch(ctx, effects);
    }

    pub(crate) fn drain_replies(&mut self, ctx: &egui::Context) {
        while let Ok(reply) = self.reply_rx.try_recv() {
            match reply {
                Reply::ScanCompleted(paths) => {
                    let effects = self.core.handle(Intent::ScanCompleted(paths));
                    self.dispatch(ctx, effects);
                    // 重扫后图库为空：核心回到无图状态，画面同步清掉（工单 16）。
                    if self.core.view() == View::Empty {
                        self.texture = None;
                        self.texture_file_size = None;
                        self.incoming = None;
                        self.incoming_file_size = None;
                        self.transition = None;
                        self.pipeline.drop_incoming();
                        self.pipeline.clear_current();
                        self.reset_hover_path(now_ms(ctx));
                    }
                }
                Reply::Loaded { seq, image } => {
                    // 序号裁决归管线：过期回送（换文件夹之前）不碰当前
                    // 画面与状态，也不通知核心。
                    let decision = self
                        .pipeline
                        .nav_reply(seq, image.as_ref().map(|image| image.path.as_path()));
                    if decision == NavDecision::Stale {
                        continue;
                    }
                    match image {
                        Some(image)
                            if self.core.autoplay_load_in_flight() && self.core.frame_visible() =>
                        {
                            self.held_autoplay = Some(HeldAutoplay {
                                image,
                                viewport: None,
                            });
                        }
                        image => self.finish_navigation_load(ctx, image),
                    }
                }
                Reply::Refreshed { image } => {
                    // 当前图刷新只替换纹理；失败或图像比例变更时保留旧图状态。
                    let showing = match self.core.view() {
                        View::Showing(path) => Some(path.clone()),
                        _ => None,
                    };
                    let decision = self.pipeline.refresh_reply(
                        image.as_ref().map(|image| image.path.as_path()),
                        showing.as_deref(),
                        // 转场期间不换图：刷新回送按管线守卫丢弃，
                        // 免得正在播出场动画的旧纹理被中途替换。
                        self.transition.is_some(),
                    );
                    if decision == RefreshDecision::Swap {
                        if let Some(image) = image {
                            self.geometry
                                .set_image_aspect(Some(display_image_aspect(&image)));
                            self.upload(ctx, image);
                            self.texture = self.incoming.take();
                            self.texture_file_size = self.incoming_file_size.take();
                        }
                    }
                }
            }
        }
        self.refresh_display_data(ctx);
    }

    pub(crate) fn update_geometry_and_autoplay(&mut self, ctx: &egui::Context, resizing: bool) {
        let Some(mut held) = self.held_autoplay.take() else {
            self.update_window_geometry(ctx);
            return;
        };
        if !self.core.frame_visible() {
            self.finish_navigation_load(ctx, Some(held.image));
            self.update_window_geometry(ctx);
            return;
        }
        if resizing {
            self.held_autoplay = Some(held);
            self.update_window_geometry(ctx);
            return;
        }

        let previous_aspect = self.geometry.image_aspect();
        self.geometry
            .set_image_aspect(Some(display_image_aspect(&held.image)));
        let now = now_ms(ctx);
        if let Some(expected) = self.update_window_geometry(ctx) {
            let viewport = held.viewport.get_or_insert(PendingViewportSize {
                expected,
                deadline_ms: now + 250,
                previous_aspect,
            });
            viewport.expected = expected;
        }
        let actual = ctx.viewport_rect().size();
        let ready = held.viewport.as_ref().is_none_or(|viewport| {
            let [w, h] = viewport.expected;
            (actual.x - w).abs() <= 1.0 && (actual.y - h).abs() <= 1.0
                // OS 未接受尺寸时不冻结轮播（例如已经最大化）。
                || now >= viewport.deadline_ms
        });
        if ready {
            self.finish_navigation_load(ctx, Some(held.image));
        } else {
            self.held_autoplay = Some(held);
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn finish_navigation_load(&mut self, ctx: &egui::Context, image: Option<DisplayImage>) {
        let shown = image.as_ref().map(|image| image.path.clone());
        if let Some(image) = image {
            self.geometry
                .set_image_aspect(Some(display_image_aspect(&image)));
            self.upload(ctx, image);
        }
        let effects = self.core.handle(Intent::LoadCompleted {
            shown,
            now_ms: now_ms(ctx),
        });
        self.dispatch(ctx, effects);
        // 动画已起时由 advance_transition 在完成时转正。
        if self.transition.is_none() && self.incoming.is_some() {
            self.texture = self.incoming.take();
            self.texture_file_size = self.incoming_file_size.take();
            self.pipeline.promote_incoming();
        }
        // 导航全失败时核心保留当前图；只有回到无图状态才清纹理。
        if self.core.view() == View::Empty {
            self.texture = None;
            self.texture_file_size = None;
            self.pipeline.clear_current();
            self.reset_hover_path(now_ms(ctx));
        }
    }
}
