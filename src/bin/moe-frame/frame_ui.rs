//! 每帧界面（eframe::App::ui）：滑动绘制、右键菜单、设置窗视口。

use super::*;

impl eframe::App for FrameApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // 本帧相框绘制矩形（视口逻辑坐标）：下方 CentralPanel 以
        // Frame::NONE 无边距铺满本 Ui，面板内的绘制矩形与此同
        // 值；窗口实况快照（窗口投影工单 03）的 draw_rect 取这
        // 一份，换算口径在库 window_probe。
        let draw_rect = ui.max_rect();
        if !self.started {
            self.started = true;
            startup_marker("first-frame", "phase=egui-first-ui");
            let effects = self.core.handle(Intent::Started);
            self.dispatch(&ctx, effects);
        }
        // 几何会在松手帧接收最后一份用户尺寸；下一帧再执行到期的轮播。
        let resizing = self.native_gesture == Some(NativeGesture::Resize);
        self.core.set_autoplay_deferred(resizing);
        self.drain_replies(&ctx);
        self.update_geometry_and_autoplay(&ctx, resizing);
        let now = now_ms(&ctx);
        // 轻提示到期自动清除（图片整理专题工单 01/02），清除后回归静止零重绘基线。
        if self
            .toast
            .as_ref()
            .is_some_and(|toast| now >= toast.until_ms)
        {
            self.toast = None;
        }
        // 全局同步轮询（工单 04）：只在本帧（既有调度唤醒的帧）顺手
        // stat 一次配置修改时间，不新增唤醒——静止零重绘口径不变，
        // 多实例时由工单 03 的跟随心跳帧承载，延迟约一个心跳周期。
        self.poll_global_sync(&ctx, now);
        let tick_effects = self.core.handle(Intent::Tick { now_ms: now });
        self.dispatch(&ctx, tick_effects);
        // 转场推进（工单 02）：到期回送完成并在此刻转正纹理；
        // 在绘制之前跑，本帧画出的就是完成后的状态。
        self.advance_transition(&ctx);
        // 托盘（工单 17）：首帧在事件循环内建托盘；之后每帧收托盘事件——
        // 左键单击按焦点三分支召回（tray-only 工单 01），菜单项走与相框菜单相同的核心意图，隐藏时同样有效。
        if !self.tray_tried {
            self.tray_tried = true;
            self.tray = build_tray(
                self.core.frame_visible(),
                self.core.is_playing(),
                self.instance_number,
            );
        }
        let mut tray_intents: Vec<Intent> = Vec::new();
        let mut tray_settings = false;
        let mut tray_new_frame = false;
        let mut tray_exit_all = false;
        // 「退出全部相框」的接收侧（工单 04）：别的实例在给本窗置了
        // 退出属性并投递 WM_CLOSE 后，本帧读到属性即走自身正常退出
        // 路径（与托盘「退出」同一意图：几何冲刷、清在运行标记、
        // 摘托盘）。普通关闭没有属性，仍走关闭即隐藏，不受影响。
        if super::snap_enum::take_exit_all_request(self.hwnd) {
            self.dock.suppress_exit_relayout = true;
            tray_intents.push(Intent::ExitRequested);
        }
        while let Ok(event) = self.tray_event_rx.try_recv() {
            if let tray_icon::TrayIconEvent::Click {
                button,
                button_state,
                ..
            } = event
            {
                if let Some(intent) = tray_click_intent(button, button_state, frame_focused(&ctx)) {
                    tray_intents.push(intent);
                }
            }
        }
        if let Some(tray) = &self.tray {
            while let Ok(event) = self.menu_event_rx.try_recv() {
                let id = event.id();
                if id == tray.show_hide.id() {
                    // 菜单项按标签语义给终态：菜单弹出时相框必失焦，走三分支会被
                    // 判成「只唤回」，「关闭相框」就点不动。
                    tray_intents.push(Intent::SetFrameVisibleRequested {
                        visible: !self.core.frame_visible(),
                    });
                } else if id == tray.play_pause.id() {
                    tray_intents.push(Intent::PlayPauseToggled { now_ms: now });
                } else if id == tray.prev.id() {
                    tray_intents.push(Intent::PrevRequested);
                } else if id == tray.next.id() {
                    tray_intents.push(Intent::NextRequested);
                } else if id == tray.settings.id() {
                    tray_settings = true;
                } else if id == tray.new_frame.id() {
                    tray_new_frame = true;
                } else if id == tray.exit_all.id() {
                    tray_exit_all = true;
                } else if id == tray.exit.id() {
                    tray_intents.push(Intent::ExitRequested);
                }
            }
        }
        for intent in tray_intents {
            let effects = self.core.handle(intent);
            self.dispatch(&ctx, effects);
        }
        if tray_settings {
            self.request_settings(&ctx);
        }
        if tray_new_frame {
            spawn_new_frame();
        }
        if tray_exit_all {
            // 退出全部（工单 04）：先给全部伙伴发退出请求，各实例走
            // 自身退出路径；本实例最后退出（同一意图收尾），全部跳过补位重排。
            self.dock.suppress_exit_relayout = true;
            super::snap_enum::exit_all_partners(self.hwnd, ctx.pixels_per_point());
            let effects = self.core.handle(Intent::ExitRequested);
            self.dispatch(&ctx, effects);
        }
        // 关闭只隐藏（工单 17）：拦截窗口关闭请求（含 Alt+F4）改走核心的
        // 关闭即隐藏；明确退出已置 exiting 时不拦截，关窗即结束进程。
        if !self.exiting && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            let effects = self.core.handle(Intent::CloseRequested);
            self.dispatch(&ctx, effects);
        }
        self.handle_keys(&ctx, now);
        let mut menu_window_level = None;
        let requested_window_level = self.window_level;
        let mut menu_intent: Option<Intent> = None;
        let mut menu_settings = false;
        let mut menu_detach = false;
        let mut menu_image_action: Option<image_actions::MenuImageAction> = None;
        // 窗口永远透明创建（V2 相框外观专题工单 01）：画哪一层、
        // 面板铺不铺底、空状态提示怎么落，由布局接缝的绘制计划
        // 一次裁决（frame_layout::paint_plan，工单 04）——极简靠
        // 面板黑底保持 V1 视觉；内置三层与阴影由 frame_paint 照
        // 计划绘制（工单 02）；自定义相框图生效时（工单 03）面板
        // 不铺底，相框图的透明像素（洞与异形外轮廓）直接透出
        // 桌面，宿主只画画面区域的插画与九宫格八区。
        self.ensure_frame_art_texture(&ctx);
        let effective = self.effective_appearance();
        // 窗口实况快照（窗口投影工单 03）：外观模式切换生效的这
        // 一帧记一行快照（每进程至多 3 次、首报只建基线，判定
        // 在库 window_probe）——样式与窗口/绘制矩形的实况对账。
        if self.window_probe.note_appearance(effective) {
            super::window_probe::snapshot(
                self.hwnd,
                "appearance",
                draw_rect,
                ctx.pixels_per_point(),
            );
        }
        let plan = moe_frame::frame_layout::paint_plan(effective, self.texture.is_some());
        let panel_fill = if plan.panel_opaque {
            egui::Color32::BLACK
        } else {
            egui::Color32::TRANSPARENT
        };
        let panel = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(panel_fill))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let image_rect = self.image_rect_for(rect, effective);
                self.update_hover_path(ui.ctx(), image_rect, now);
                let painter = ui.painter();
                // 内置画框（含自定义未生效时的回退）由 frame_paint
                // 整窗绘制：三层、阴影与空状态提示都在其内部；绘制
                // 参数取生效外观携带的那份（回退时是默认参数）。
                if let EffectiveAppearance::Builtin(frame) = effective {
                    self.paint_builtin_frame(painter, rect, frame);
                    return;
                }
                if self.paint_stage(painter, image_rect) {
                    // 舞台已画（当前图或转场中的新旧两图）。
                } else if let moe_frame::frame_layout::HintPaint::Floating { outline } = plan.hint {
                    // 空状态提示浮在画面区域中央：自定义生效时这里
                    // 是相框图的洞，背景是透出的桌面——先衬一层深色
                    // 描影再落浅字，明暗桌面上都可读（工单 04）。
                    let hint_text = "右键打开设置，选择图库文件夹";
                    let hint_font = egui::FontId::proportional(15.0);
                    if outline {
                        painter.text(
                            image_rect.center() + egui::vec2(1.0, 1.0),
                            egui::Align2::CENTER_CENTER,
                            hint_text,
                            hint_font.clone(),
                            egui::Color32::from_black_alpha(160),
                        );
                    }
                    painter.text(
                        image_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        hint_text,
                        hint_font,
                        egui::Color32::from_rgb(200, 200, 200),
                    );
                }
                // 自定义相框图九宫格（工单 03）：八区盖在插画之上，
                // 洞区不绘制；相框图的透明像素不被覆画——异形外
                // 轮廓的透明处因此直接透出桌面（工单 04）。
                if plan.frame_paint == moe_frame::frame_layout::FramePaint::CustomArt {
                    if let FrameArtHost::Loaded {
                        analysis,
                        texture: Some(art_texture),
                        ..
                    } = &self.frame_art
                    {
                        let layout = nine_slice_layout(analysis, to_layout_rect(rect));
                        let art_size = [analysis.art_size[0] as f32, analysis.art_size[1] as f32];
                        for region in layout.regions {
                            let src_uv = egui::Rect::from_min_max(
                                egui::pos2(
                                    region.src.left / art_size[0],
                                    region.src.top / art_size[1],
                                ),
                                egui::pos2(
                                    region.src.right / art_size[0],
                                    region.src.bottom / art_size[1],
                                ),
                            );
                            painter.image(
                                art_texture.id(),
                                to_egui_rect(region.dst),
                                src_uv,
                                egui::Color32::WHITE,
                            );
                        }
                    }
                }
                // 极简与自定义相框图外观的底部短暂轻提示与悬停相对路径浮层：严格绘制并裁剪在 image_rect 内。
                self.paint_toast(painter, image_rect);
                self.paint_hover_path(painter, image_rect);
            });
        let playing = self.core.is_playing();
        let showing_path = match self.core.view() {
            View::Showing(path) => Some(path),
            View::Empty => None,
        };
        let move_target_refs: Vec<moe_frame::image_ops::MoveTargetRef<'_>> = self
            .move_targets
            .iter()
            .map(|target| {
                moe_frame::image_ops::MoveTargetRef::new(&target.path, target.alias.as_deref())
            })
            .collect();
        let move_target_labels = moe_frame::image_ops::format_move_target_labels(&move_target_refs);
        let move_targets_snapshot: Vec<(PathBuf, String)> = self
            .move_targets
            .iter()
            .zip(move_target_labels)
            .map(|(target, label)| (PathBuf::from(&target.path), label))
            .collect();
        // 相框右键菜单（多实例吸附工单 04 + 图片整理专题工单 01/02）：
        // 有图时在「暂停 / 播放」之后用分隔线包夹显示「移动图片」子菜单与醒目红色
        // 「删除图片」；无图空状态隐藏这两项及多余分隔线。
        // 「退出」只退本实例，与托盘「退出全部相框」分工。
        panel
            .response
            .interact(egui::Sense::click())
            .context_menu(|ui| {
                if ui.button("上一张").clicked() {
                    menu_intent = Some(Intent::PrevRequested);
                    ui.close();
                }
                if ui.button("下一张").clicked() {
                    menu_intent = Some(Intent::NextRequested);
                    ui.close();
                }
                if ui.button(if playing { "暂停" } else { "播放" }).clicked() {
                    menu_intent = Some(Intent::PlayPauseToggled { now_ms: now });
                    ui.close();
                }
                if let Some(current_path) = &showing_path {
                    ui.separator();
                    ui.menu_button("移动图片", |ui| {
                        for (target_dir, label) in &move_targets_snapshot {
                            if ui.button(label.as_str()).clicked() {
                                menu_image_action =
                                    Some(image_actions::MenuImageAction::MoveToSaved {
                                        path: current_path.clone(),
                                        target_dir: target_dir.clone(),
                                        target_label: label.clone(),
                                    });
                                ui.close();
                            }
                        }
                        if !move_targets_snapshot.is_empty() {
                            ui.separator();
                        }
                        if ui.button("选择其他目录…").clicked() {
                            menu_image_action =
                                Some(image_actions::MenuImageAction::MoveToPicked {
                                    path: current_path.clone(),
                                });
                            ui.close();
                        }
                    });
                    let delete_label =
                        egui::RichText::new("删除图片").color(egui::Color32::from_rgb(220, 68, 68));
                    if ui.button(delete_label).clicked() {
                        menu_image_action = Some(image_actions::MenuImageAction::Delete {
                            path: current_path.clone(),
                        });
                        ui.close();
                    }
                    ui.separator();
                }
                // 脱离吸附组（工单 06，审查修复 F5 改定）：出现
                // 条件为「本窗有基座属性，或有直接从属指向本
                // 窗」（守菜单瘦身口径）；点击双向清属性（清本
                // 窗基座 + 清直接从属指向本窗的基座），位置不变。
                if moe_frame::edge_dock::snap_detach_menu_visible(
                    self.snap_detach_available,
                    self.dock.mode,
                ) && ui.button("脱离吸附组").clicked()
                {
                    menu_detach = true;
                    ui.close();
                }
                if ui
                    .selectable_label(
                        requested_window_level == egui::WindowLevel::AlwaysOnTop,
                        if requested_window_level == egui::WindowLevel::AlwaysOnTop {
                            "✓ 置于顶层"
                        } else {
                            "置于顶层"
                        },
                    )
                    .clicked()
                {
                    menu_window_level = Some(
                        if requested_window_level == egui::WindowLevel::AlwaysOnTop {
                            egui::WindowLevel::Normal
                        } else {
                            egui::WindowLevel::AlwaysOnTop
                        },
                    );
                    ui.close();
                }
                if ui
                    .selectable_label(
                        requested_window_level == egui::WindowLevel::AlwaysOnBottom,
                        if requested_window_level == egui::WindowLevel::AlwaysOnBottom {
                            "✓ 置于底层"
                        } else {
                            "置于底层"
                        },
                    )
                    .clicked()
                {
                    menu_window_level = Some(
                        if requested_window_level == egui::WindowLevel::AlwaysOnBottom {
                            egui::WindowLevel::Normal
                        } else {
                            egui::WindowLevel::AlwaysOnBottom
                        },
                    );
                    ui.close();
                }
                if ui.button("设置").clicked() {
                    menu_settings = true;
                    ui.close();
                }
                if ui.button("退出").clicked() {
                    menu_intent = Some(Intent::ExitRequested);
                    ui.close();
                }
            });
        if let Some(level) = menu_window_level {
            self.window_level = level;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        }
        // 置顶守擂（置顶守擂工单 01）：层级命令只有上面菜单一处发送
        // 点，扰动后无人恢复——非 Normal 层级在失焦边沿（置顶带内排
        // 序变化的时刻）由守擂判定重申一次。判定在库 level_guard，
        // 宿主只采样焦点、发命令；重申前自检置顶标记并按分类变化
        // 记一行日志，区分「标记被摘」与「带内重排」。自检只对置
        // 顶有意义：置底窗本无置顶标记，读到「不在」不是被摘——
        // 非置顶层级传 Unknown，不分类、不记日志（重申照常发；
        // 判定层对非置顶同样一律不分类，双保险）。重申只走
        // viewport 命令：不新增 SetWindowPos 直调、不激活窗口。
        let focused_now = frame_focused(&ctx);
        // 窗口实况快照（窗口投影工单 03）：首次失焦与守擂自检同
        // 点位搭车——同一次焦点采样、同一帧判定；每进程只记一
        // 次，判定在库 window_probe。样式若在失焦前后被 winit
        // 写回，自愈的 restrip 行与本行在日志里正好对账。
        if self.window_probe.poll_focus(focused_now) {
            super::window_probe::snapshot(
                self.hwnd,
                "focus-loss",
                draw_rect,
                ctx.pixels_per_point(),
            );
        }
        if self.level_guard.poll(self.window_level, focused_now, now) {
            let mark = if self.window_level == egui::WindowLevel::AlwaysOnTop {
                topmost_mark(self.hwnd)
            } else {
                moe_frame::level_guard::TopmostMark::Unknown
            };
            let cause = self.level_guard.note_reassert(self.window_level, mark);
            if let Some(cause) = cause {
                level_guard_record(
                    "reassert",
                    &format!("level={:?} cause={cause:?}", self.window_level),
                );
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(self.window_level));
        }
        self.handle_pointer(&ctx);
        if let Some(intent) = menu_intent {
            let effects = self.core.handle(intent);
            self.dispatch(&ctx, effects);
        }
        if let Some(action) = menu_image_action {
            self.execute_menu_image_action(&ctx, action, now);
        }
        if menu_settings {
            self.request_settings(&ctx);
        }
        if menu_detach {
            // 双向清属性（审查修复 F5）：清本窗基座属性 + 枚举
            // 伙伴逐个比对、清直接从属窗上指向本窗的基座属性；
            // 与本窗相关的属性关系全清才算脱离（基座窗点此项同
            // 样生效）。锚边下一帧按新关系 + 直接接触重新派生，
            // 不在此清。
            let own_id = self.hwnd as u64;
            super::snap_enum::clear_base(own_id);
            for partner in super::snap_enum::relation_partners(self.hwnd, ctx.pixels_per_point()) {
                if partner.base == Some(own_id) {
                    super::snap_enum::clear_base(partner.id);
                }
            }
            self.snap_detach_available = false;
        }
        if self.settings_open {
            self.show_settings(&ctx, now);
        }
        // 托盘菜单文案跟随核心的真实状态（工单 17），只在变化时更新。
        if let Some(tray) = &self.tray {
            let state = (self.core.frame_visible(), self.core.is_playing());
            if self.tray_state != Some(state) {
                self.tray_state = Some(state);
                tray.show_hide.set_text(if state.0 {
                    "关闭相框"
                } else {
                    "显示相框"
                });
                tray.play_pause
                    .set_text(if state.1 { "暂停" } else { "播放" });
            }
        }
        if self.texture.is_none() || !matches!(self.core.view(), View::Showing(_)) {
            self.hover_frame = self.hover_path.update(false, true, now);
        }
        // 原生缩放期间 egui 不一定收到松手事件，短间隔低频确认手势结束。
        if resizing || self.native_gesture == Some(NativeGesture::Resize) {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if let Some(delay) = next_frame_delay(
            self.core.frame_visible(),
            self.pipeline.load_in_flight(),
            self.heal_repaint_until_ms,
            self.transition.as_ref().map(|t| t.deadline_ms()),
            self.hover_frame.wakeup,
            self.geometry
                .settle_deadline_secs()
                .map(|secs| (secs.max(0.0) * 1000.0) as u64),
            self.toast.as_ref().map(|toast| toast.until_ms),
            self.core.next_deadline_ms(),
            now,
        ) {
            ctx.request_repaint_after(delay);
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        transparent_clear_color()
    }
}

/// 相框窗的清屏色（窗口投影工单 04）：恒为全透明。eframe 的默认
/// clear_color 返回 (12,12,12,180) 的半透明深灰——其源码自陈是给
/// 未处理透明选项的应用留的占位缺省，glow 集成每帧以此清屏；本应
/// 用从未覆盖它，于是窗口表面每个未被绘制覆盖的像素（正是异形相
/// 框图轮廓外的透明区）都带着这层深灰被 DWM 合成到桌面——这正是
/// 异形相框四周那圈与窗口矩形严丝合缝、1px 硬边、等效 black @
/// ≈150/255 暗带的最大嫌疑（归因链与探针定案见工单 04 与工单 03
/// Comments；alpha 呈现链未逐环追认，最终以工单 04 的实机结果为
/// 判据）。透明窗必须清为
/// 全透明，透明区才回归真透明；不透明绘制逐像素覆盖清屏，不受
/// 影响。独立成自由函数是为让回归测试钉死全零，防后人误改回非
/// 透明。
pub(crate) fn transparent_clear_color() -> [f32; 4] {
    [0.0, 0.0, 0.0, 0.0]
}

/// 重申前自检：读本窗扩展样式里的置顶标记（WS_EX_TOPMOST），
/// 口径与 window-validation 的 window_long 观测一致（SetLastError
/// 清零后读、真错误才算失败）。句柄未就绪或读取失败按 Unknown：
/// 只影响守擂日志的分类，不影响重申本身。
fn topmost_mark(hwnd: isize) -> moe_frame::level_guard::TopmostMark {
    use moe_frame::level_guard::TopmostMark;
    use windows_sys::Win32::{
        Foundation::{GetLastError, SetLastError, HWND},
        UI::WindowsAndMessaging::{GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOPMOST},
    };
    if hwnd == 0 {
        return TopmostMark::Unknown;
    }
    // SAFETY: hwnd 是本进程相框窗口的句柄，在 UI 线程上读其扩展
    // 样式是纯查询，不改窗口状态。
    let ex_style = unsafe {
        SetLastError(0);
        let value = GetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE);
        if value == 0 && GetLastError() != 0 {
            return TopmostMark::Unknown;
        }
        value
    };
    if ex_style & WS_EX_TOPMOST as isize != 0 {
        TopmostMark::Present
    } else {
        TopmostMark::Missing
    }
}

/// 帧尾的下一帧唤醒裁决（纯函数，回归测试钉住），优先级从高到低：
/// 隐藏低频心跳 → 导航加载轮询 → 转场动画与悬停浮层淡入淡出帧（≤16ms，
/// 截止已过为 0）→ 治愈保活 → 几何落盘结算、轻提示到期、悬停停留到期与轮播
/// 截止取更早者；都不命中则不唤醒（None），避免空转重绘。工单 06 起本裁决
/// 不再含任何吸附轮询间隔——轮询跟随已整段拆除，静止零重绘回到基线。
// 参数即裁决的全部输入事实，逐项平铺便于回归测试逐项钉住。
#[allow(clippy::too_many_arguments)]
pub(crate) fn next_frame_delay(
    frame_visible: bool,
    load_in_flight: bool,
    heal_repaint_until_ms: u64,
    transition_deadline_ms: Option<u64>,
    hover_wakeup: moe_frame::hover_path::HoverWakeup,
    geom_settle_ms: Option<u64>,
    toast_deadline_ms: Option<u64>,
    next_deadline_ms: Option<u64>,
    now_ms: u64,
) -> Option<Duration> {
    use moe_frame::hover_path::HoverWakeup;

    if !frame_visible {
        // 隐藏期间保持低频心跳（工单 17）：托盘事件在 ui() 里轮询，暂停且
        // 隐藏时没有轮播截止时刻可唤醒，心跳保证托盘点击/菜单及时被处理；
        // 轮播 Tick 仍按各自截止时刻在心跳帧上判定，不受影响。
        return Some(Duration::from_millis(250));
    }
    if load_in_flight {
        return Some(Duration::from_millis(50));
    }

    let transition_step = transition_deadline_ms
        .map(|deadline| Duration::from_millis(deadline.saturating_sub(now_ms).min(16)));
    let hover_anim_step = match hover_wakeup {
        HoverWakeup::AnimateUntil(deadline) => Some(Duration::from_millis(
            deadline.saturating_sub(now_ms).min(16),
        )),
        HoverWakeup::None | HoverWakeup::DwellUntil(_) => None,
    };
    if let Some(anim_step) = [transition_step, hover_anim_step]
        .into_iter()
        .flatten()
        .min()
    {
        // 转场动画（工单 02）与悬停浮层淡入/淡出：按墙钟连续出帧，单次等待
        // 不超过一帧（16ms）；截止已过回 0。
        return Some(anim_step);
    }

    if now_ms < heal_repaint_until_ms {
        // 治愈保活（.scratch/blur-heal 工单 01）：当前图口径已过期、刷新
        // 在等停稳计时走完；保活出帧让它不依赖聚焦等外部唤醒。
        return Some(Duration::from_millis(50));
    }

    let rotation =
        next_deadline_ms.map(|deadline| Duration::from_millis(deadline.saturating_sub(now_ms)));
    let settle =
        geom_settle_ms.map(|deadline| Duration::from_millis(deadline.saturating_sub(now_ms)));
    let toast =
        toast_deadline_ms.map(|deadline| Duration::from_millis(deadline.saturating_sub(now_ms)));
    let hover_dwell = match hover_wakeup {
        HoverWakeup::DwellUntil(deadline) => {
            Some(Duration::from_millis(deadline.saturating_sub(now_ms)))
        }
        HoverWakeup::None | HoverWakeup::AnimateUntil(_) => None,
    };
    // 几何还没停稳 0.6 秒、轻提示尚未到期或悬停正等待 300ms 停留：截止时刻前
    // 必须再出一帧，否则落盘、轻提示清屏或悬停淡入会被拖延到下一次轮播唤醒。
    [rotation, settle, toast, hover_dwell]
        .into_iter()
        .flatten()
        .min()
}

#[cfg(test)]
mod tests {
    use super::next_frame_delay;
    use moe_frame::hover_path::HoverWakeup;
    use std::time::Duration;

    #[test]
    fn hidden_frame_keeps_the_slow_heartbeat_above_all() {
        assert_eq!(
            next_frame_delay(
                false,
                true,
                u64::MAX,
                None,
                HoverWakeup::None,
                None,
                Some(1_500),
                Some(0),
                1_000
            ),
            Some(Duration::from_millis(250))
        );
    }

    #[test]
    fn load_in_flight_polls_fast() {
        assert_eq!(
            next_frame_delay(
                true,
                true,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                Some(9_000),
                1_000
            ),
            Some(Duration::from_millis(50))
        );
    }

    #[test]
    fn transition_wakes_per_frame_and_immediately_once_due() {
        // 转场进行中：距截止还远也只睡一帧（16ms），保证连续绘制。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                Some(9_000),
                HoverWakeup::None,
                None,
                None,
                None,
                1_000
            ),
            Some(Duration::from_millis(16))
        );
        // 距截止 5ms：睡 5ms，到期帧不迟到。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                Some(1_005),
                HoverWakeup::None,
                None,
                None,
                None,
                1_000
            ),
            Some(Duration::from_millis(5))
        );
        // 截止已过：0ms，下一帧立即回送完成（不漏发、不拖延）。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                Some(900),
                HoverWakeup::None,
                None,
                None,
                None,
                1_000
            ),
            Some(Duration::from_millis(0))
        );
        // 转场优先于治愈保活、轻提示与轮播截止，但低于隐藏心跳与加载轮询。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                u64::MAX,
                Some(9_000),
                HoverWakeup::None,
                None,
                Some(2_000),
                Some(60_000),
                1_000
            ),
            Some(Duration::from_millis(16))
        );
    }

    #[test]
    fn heal_keepalive_beats_the_slide_deadline() {
        // 保活窗口内（now < 截止）：50ms 出帧，不睡到轮播截止。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                3_000,
                None,
                HoverWakeup::None,
                None,
                None,
                Some(60_000),
                1_000
            ),
            Some(Duration::from_millis(50))
        );
    }

    #[test]
    fn expired_heal_window_falls_back_to_the_slide_deadline() {
        assert_eq!(
            next_frame_delay(
                true,
                false,
                3_000,
                None,
                HoverWakeup::None,
                None,
                None,
                Some(60_000),
                3_000
            ),
            Some(Duration::from_millis(57_000))
        );
        // 截止已过按 0 处理，不欠账。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                Some(500),
                1_000
            ),
            Some(Duration::from_millis(0))
        );
    }

    #[test]
    fn idle_without_deadline_requests_nothing() {
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                None,
                1_000
            ),
            None
        );
    }
    #[test]
    fn geometry_settle_wakes_earlier_than_the_slide_deadline() {
        // 轮播还剩 10 秒，但几何 0.4 秒后结算：先出帧把位置写盘。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                Some(1_400),
                None,
                Some(11_000),
                1_000
            ),
            Some(Duration::from_millis(400))
        );
        // 轮播比结算更早时按轮播走。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                Some(11_000),
                None,
                Some(1_500),
                1_000
            ),
            Some(Duration::from_millis(500))
        );
    }

    #[test]
    fn toast_deadline_wakes_once_and_clearing_restores_idle_zero_redraw() {
        // 暂停且无其他截止时，轻提示按截止时刻安排单次唤醒。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                Some(2_500),
                None,
                1_000
            ),
            Some(Duration::from_millis(1_500))
        );
        // 轻提示早于轮播截止时优先在轻提示到期点唤醒。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                Some(2_200),
                Some(30_000),
                1_000
            ),
            Some(Duration::from_millis(1_200))
        );
        // 轻提示已过期（尚未清除）立即唤醒 0ms。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                Some(2_500),
                None,
                2_600
            ),
            Some(Duration::from_millis(0))
        );
        // 轻提示清除后回到 None（静止零重绘基线）。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                None,
                2_600
            ),
            None
        );
    }

    #[test]
    fn no_snap_poll_wake_remains_after_follow_removal() {
        // 工单 06：轮询跟随拆除后，唤醒裁决不再含吸附轮询间隔——
        // 无截止时不唤醒（静止零重绘基线）；有轮播截止时只按它走。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                None,
                1_000
            ),
            None
        );
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                Some(60_000),
                1_000
            ),
            Some(Duration::from_millis(59_000))
        );
    }

    #[test]
    fn edge_dock_adds_zero_polling_wake_and_preserves_idle_zero_redraw() {
        // ADR-0006：贴边停靠走触发方原子重排 + 轻量唤醒消息，不向 next_frame_delay
        // 新增任何轮询间隔；暂停、可见且无到期任务时仍严格返回 None。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                None,
                2_000
            ),
            None
        );
        // 仅当存在真实几何停稳截止时按截止唤醒，结束后重回 None。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                Some(2_600),
                None,
                None,
                2_000
            ),
            Some(Duration::from_millis(600))
        );
    }

    #[test]
    fn hover_wakeup_schedules_dwell_and_animation_without_breaking_idle_zero_redraw() {
        use moe_frame::hover_path::HoverWakeup;

        // 300ms 停留等待期：预约单次精确唤醒，且与轻提示/几何结算/轮播截止取最早者。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::DwellUntil(1_300),
                None,
                None,
                None,
                1_000,
            ),
            Some(Duration::from_millis(300))
        );
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::DwellUntil(1_300),
                None,
                Some(1_150),
                Some(5_000),
                1_000,
            ),
            Some(Duration::from_millis(150))
        );

        // 淡入/淡出动画期间：短帧唤醒不超过 16ms，尾帧按实际剩余毫秒唤醒，且优先级与转场同量级（高于治愈保活）。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                u64::MAX,
                None,
                HoverWakeup::AnimateUntil(1_450),
                None,
                None,
                Some(10_000),
                1_300,
            ),
            Some(Duration::from_millis(16))
        );
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::AnimateUntil(1_450),
                None,
                None,
                None,
                1_445,
            ),
            Some(Duration::from_millis(5))
        );
        // 与转场同时存在时取更小短帧步长，仍受隐藏心跳与加载轮询压制。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                Some(1_307),
                HoverWakeup::AnimateUntil(1_450),
                None,
                None,
                None,
                1_300,
            ),
            Some(Duration::from_millis(7))
        );
        assert_eq!(
            next_frame_delay(
                true,
                true,
                0,
                None,
                HoverWakeup::AnimateUntil(1_450),
                None,
                None,
                None,
                1_300,
            ),
            Some(Duration::from_millis(50))
        );
        assert_eq!(
            next_frame_delay(
                false,
                false,
                0,
                None,
                HoverWakeup::AnimateUntil(1_450),
                None,
                None,
                None,
                1_300,
            ),
            Some(Duration::from_millis(250))
        );

        // 稳态（全隐或全显）返回 HoverWakeup::None：无其他截止时严格返回 None（零重绘）。
        assert_eq!(
            next_frame_delay(
                true,
                false,
                0,
                None,
                HoverWakeup::None,
                None,
                None,
                None,
                1_500,
            ),
            None
        );
    }
}
