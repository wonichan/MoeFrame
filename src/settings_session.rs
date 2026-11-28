//! 设置窗会话机（architecture-deepening 工单 02）：整个设置窗会话——
//! 打开/关闭/重开播种、两个草稿字段的全部时序、即时控件的点选收集与
//! 应用顺序——收进一个 egui-free 状态机。宿主每帧采样事件喂进来、
//! 渲染借它的草稿文字、执行它返回的动作；定位居中留宿主。
//!
//! 时序规则（工单 19 定案，本模块是唯一实现）：打字只是草稿；失焦或
//! 回车才结算，其中失焦延迟一帧在帧尾结算，给同帧的关闭/重扫/选文件
//! 夹留否决位——关闭丢弃、重扫与选文件夹不提交，都是本模块内部的事
//! 件顺序，不靠宿主的调用顺序。外部改值不设通知通道：宿主每帧帧首递交生效值快照，
//! 基线与快照不一致的字段草稿作废重播种。原 settings_draft 的两条
//! 结算函数已吸收为本模块的内部实现，不再是公开面。

use crate::{
    config::{
        move_target_path_eq, normalize_move_target_alias, parse_interval_draft, Animation,
        AppearanceMode, BuiltinFrame, FramePreset, MoveTarget, PlaybackMode,
    },
    edge_dock::{EdgeDock, EdgeDockButton},
};

/// 带草稿的输入字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Path,
    Seconds,
}

/// 宿主每帧递交的当前生效值快照：帧首作废比对、结算与模式点选
/// 守卫都以它为准（点选在本帧内改动的生效值由 end_frame 内部推进）。
#[derive(Clone, Debug)]
pub struct EffectiveValues {
    pub folder_text: String,
    pub interval_secs: i64,
    pub mode: PlaybackMode,
    /// 切换动画档位（切换动画专题工单 04）：点选同值守卫以它为准，
    /// 生效值归核心持有，宿主快照自 `core.animation()` 取。
    pub animation: Animation,
    pub appearance: AppearanceMode,
    /// 内置画框参数（工单 02）：预设与双滑杆的同值守卫以它为准。
    pub frame: BuiltinFrame,
    /// 窗口吸附全局开关（多实例吸附专题工单 02）：点选的同值守卫
    /// 以它为准，生效值归宿主持（启动自配置全局段读入）。
    pub window_snap: bool,
    /// 贴边停靠全局模式（贴边停靠专题工单 01）：按钮点选转换与
    /// 同值守卫以它为准。
    pub edge_dock: EdgeDock,
    /// 常用移动目录列表（图片整理专题工单 03）：全局共享，帧首比对
    /// 同步最新条目与别名基线，不回滚外部热同步改动。
    pub move_targets: Vec<MoveTarget>,
}

/// 打开请求的裁决。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenDecision {
    /// 此前未打开：已按生效值播种，宿主开窗。
    Opened,
    /// 已打开：宿主只需把窗带到前台，状态不动。
    FocusOnly,
}

/// 宿主在渲染中收集到的一帧点选（即时控件与窗口级动作）。
#[derive(Clone, Debug, Default)]
pub struct Picks {
    pub mode: Option<PlaybackMode>,
    pub animation: Option<Animation>,
    pub appearance: Option<AppearanceMode>,
    pub interval: Option<i64>,
    pub restore_default: bool,
    pub autostart: Option<bool>,
    /// 窗口吸附开关点选（多实例吸附专题工单 02）：即时控件，与自启同规。
    pub window_snap: Option<bool>,
    /// 贴边停靠 5 按钮点选（贴边停靠专题工单 01）：即时转换，同值守卫。
    pub edge_dock_button: Option<EdgeDockButton>,
    pub rescan: bool,
    pub folder_pick: bool,
    pub frame_art_pick: bool,
    /// 添加常用移动目录按钮点选（图片整理专题工单 03）：否决待结算，
    /// 与选文件夹、选相框图同规。
    pub move_target_pick: bool,
    /// 提交指定下标的常用移动目录别名草稿（回车或失焦触发，空或纯空白
    /// 回退为无别名；与基线一致时不产出动作）。
    pub move_target_alias_commit: Option<usize>,
    /// 上移指定下标的常用移动目录（0 或越界忽略）。
    pub move_target_up: Option<usize>,
    /// 下移指定下标的常用移动目录（末项或越界忽略）。
    pub move_target_down: Option<usize>,
    /// 删除指定下标的常用移动目录（越界忽略）。
    pub move_target_remove: Option<usize>,
    pub open_image: bool,
    pub open_folder: bool,
    pub copy_path: bool,
    pub close: bool,
    /// 内置画框参数点选（工单 02）：预设单选与框宽 / 卡纸宽滑杆。
    pub frame_preset: Option<FramePreset>,
    pub frame_width: Option<f32>,
    pub mat_width: Option<f32>,
}

/// 本帧要由宿主执行的动作，按返回顺序执行。顺序即定案的应用顺序：
/// 回车结算 → 模式 → 切换动画 → 外观 → 内置画框参数（预设 → 框宽 → 卡纸宽）→
/// 间隔预设 → 恢复默认 → 自启 → 贴边停靠 → 窗口吸附开关 → 当前图三项 →
/// 关闭/重扫/选文件夹/选相框图/添加常用移动目录（后五者否决待结算）→
/// 常用移动目录别名提交/上移/下移/删除 → 帧尾待结算结算。
#[derive(Clone, Debug, PartialEq)]
pub enum SessionAction {
    CommitFolder(String),
    CommitInterval(i64),
    ApplyMode(PlaybackMode),
    ApplyAnimation(Animation),
    ApplyAppearance(AppearanceMode),
    ApplyIntervalPreset(i64),
    RestoreDefaultGeometry,
    ApplyAutostart(bool),
    ApplyEdgeDock(EdgeDock),
    ApplyWindowSnap(bool),
    OpenCurrentImage,
    OpenCurrentFolder,
    CopyCurrentPath,
    Rescan,
    PickFolder,
    PickFrameArt,
    PickMoveTarget,
    UpdateMoveTargetAlias { index: usize, alias: Option<String> },
    MoveTargetUp(usize),
    MoveTargetDown(usize),
    RemoveMoveTarget(usize),
    CloseWindow,
    ApplyFramePreset(FramePreset),
    ApplyFrameWidth(f32),
    ApplyMatWidth(f32),
}

/// 一个草稿字段的文字与播种基线。
#[derive(Default)]
struct Draft<T> {
    text: String,
    base: T,
}

/// 一条常用移动目录的别名草稿与基线（按规范化路径在外部热同步时对齐）。
struct AliasDraft {
    path: String,
    text: String,
    base: String,
    focused: bool,
}

#[derive(Default)]
pub struct SettingsSession {
    open: bool,
    path: Draft<String>,
    seconds: Draft<i64>,
    /// 上一帧失焦、本帧帧尾待结算的字段。
    pending: Option<Field>,
    /// 本帧渲染中记录到的回车/失焦（帧尾消费）。
    enter: Option<Field>,
    blurred: Option<Field>,
    /// 两字段的焦点记忆：宿主的焦点跟踪每帧借此读写，视口失焦
    /// 合成失焦时按它定位字段。
    path_focused: bool,
    seconds_focused: bool,
    /// 设置窗视口上一帧是否持有系统焦点。
    viewport_focused: bool,
    /// 帧首快照的播放模式：模式点选的同值守卫用（点选应用后随之推进）。
    mode_now: Option<PlaybackMode>,
    /// 帧首快照的切换动画档位：动画点选的同值守卫用（与 mode_now 同规）。
    animation_now: Option<Animation>,
    /// 帧首快照的外观模式：外观点选的同值守卫用（与 mode_now 同规）。
    appearance_now: Option<AppearanceMode>,
    /// 帧首快照的内置画框参数：预设与滑杆点选的同值守卫用（同规）。
    frame_now: Option<BuiltinFrame>,
    /// 帧首快照的窗口吸附开关：开关点选的同值守卫用（同规）。
    window_snap_now: Option<bool>,
    /// 帧首快照的贴边停靠模式：5 按钮转换与同值守卫用。
    edge_dock_now: Option<EdgeDock>,
    /// 帧首快照的常用移动目录列表（点选应用后随之推进）。
    move_targets_now: Vec<MoveTarget>,
    /// 常用移动目录逐条别名草稿与基线，顺序与 `move_targets_now` 一一对应。
    move_target_aliases: Vec<AliasDraft>,
}

impl SettingsSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 打开请求：未开则按生效值播种两草稿与常用移动目录别名草稿并清全部时序状态；
    /// 已开则什么都不动，宿主只聚焦。
    pub fn open_requested(&mut self, effective: &EffectiveValues) -> OpenDecision {
        if self.open {
            return OpenDecision::FocusOnly;
        }
        self.open = true;
        self.path = Draft {
            text: effective.folder_text.clone(),
            base: effective.folder_text.clone(),
        };
        self.seconds = Draft {
            text: effective.interval_secs.to_string(),
            base: effective.interval_secs,
        };
        self.pending = None;
        self.enter = None;
        self.blurred = None;
        self.path_focused = false;
        self.seconds_focused = false;
        self.viewport_focused = false;
        self.mode_now = Some(effective.mode);
        self.animation_now = Some(effective.animation);
        self.appearance_now = Some(effective.appearance);
        self.frame_now = Some(effective.frame);
        self.window_snap_now = Some(effective.window_snap);
        self.edge_dock_now = Some(effective.edge_dock);
        self.move_target_aliases.clear();
        self.sync_move_targets(&effective.move_targets);
        OpenDecision::Opened
    }

    /// 帧首：生效值快照比对——某字段的基线与快照不一致，说明生效值
    /// 已被别处（相框菜单、预设、多实例热同步）改动，该字段草稿作废
    /// 重播种，其待结算一并取消。
    pub fn begin_frame(&mut self, effective: &EffectiveValues) {
        self.mode_now = Some(effective.mode);
        self.animation_now = Some(effective.animation);
        self.appearance_now = Some(effective.appearance);
        self.frame_now = Some(effective.frame);
        self.window_snap_now = Some(effective.window_snap);
        self.edge_dock_now = Some(effective.edge_dock);
        if self.path.base != effective.folder_text {
            self.path.base = effective.folder_text.clone();
            self.path.text = effective.folder_text.clone();
            if self.pending == Some(Field::Path) {
                self.pending = None;
            }
        }
        if self.seconds.base != effective.interval_secs {
            self.seconds.base = effective.interval_secs;
            self.seconds.text = effective.interval_secs.to_string();
            if self.pending == Some(Field::Seconds) {
                self.pending = None;
            }
        }
        self.sync_move_targets(&effective.move_targets);
    }

    pub fn path_text(&self) -> &str {
        &self.path.text
    }

    pub fn path_text_mut(&mut self) -> &mut String {
        &mut self.path.text
    }

    pub fn seconds_text(&self) -> &str {
        &self.seconds.text
    }

    pub fn seconds_text_mut(&mut self) -> &mut String {
        &mut self.seconds.text
    }

    /// 焦点记忆借给宿主的焦点跟踪逐帧读写（回车抢焦点等 egui 机制
    /// 在宿主侧，记忆本身归会话）。
    pub fn path_focus_mut(&mut self) -> &mut bool {
        &mut self.path_focused
    }

    pub fn seconds_focus_mut(&mut self) -> &mut bool {
        &mut self.seconds_focused
    }

    /// 当前会话跟踪的常用移动目录条目数。
    pub fn move_target_count(&self) -> usize {
        self.move_target_aliases.len()
    }

    /// 指定常用移动目录条目的别名草稿文本（空串表示无别名）。
    pub fn move_target_alias_text(&self, index: usize) -> Option<&str> {
        self.move_target_aliases
            .get(index)
            .map(|draft| draft.text.as_str())
    }

    /// 指定常用移动目录条目的别名草稿可变引用（供 UI 文本框绑定）。
    pub fn move_target_alias_text_mut(&mut self, index: usize) -> Option<&mut String> {
        self.move_target_aliases
            .get_mut(index)
            .map(|draft| &mut draft.text)
    }

    /// 指定常用移动目录条目别名框的焦点记忆（供视口失焦自动提交）。
    pub fn move_target_alias_focus_mut(&mut self, index: usize) -> Option<&mut bool> {
        self.move_target_aliases
            .get_mut(index)
            .map(|draft| &mut draft.focused)
    }

    /// 渲染中记录到某字段回车：帧尾在点选之前立即结算（焦点保留
    /// 在框内是宿主的 egui 动作，不经本模块）。
    pub fn note_enter(&mut self, field: Field) {
        self.enter = Some(field);
    }

    /// 渲染中记录到某字段失焦：帧尾记为待结算，下一帧帧尾结算。
    pub fn note_blur(&mut self, field: Field) {
        self.blurred = Some(field);
    }

    /// 帧尾：按定案顺序产出本帧动作——视口失焦合成 → 回车结算 →
    /// 点选应用 → 关闭（丢弃待结算）/ 重扫、选文件夹、选相框图、添加常用移动目录（否决待结算）→
    /// 常用移动目录别名提交与排序/删除 → 待结算结算 → 记录本帧失焦为下帧待结算。
    pub fn end_frame(&mut self, picks: Picks, viewport_focused: bool) -> Vec<SessionAction> {
        let mut actions = Vec::new();
        let mut synthesized_alias_commit = None;
        // 点相框（另一个系统窗口）算失焦：视口焦点 true→false 且某
        // 字段还持有焦点记忆时，合成该字段的失焦（已有回车/失焦
        // 记录时不合成，与工单 19 的宿主口径一致）。
        if self.viewport_focused
            && !viewport_focused
            && self.enter.is_none()
            && self.blurred.is_none()
        {
            if self.path_focused {
                self.blurred = Some(Field::Path);
            } else if self.seconds_focused {
                self.blurred = Some(Field::Seconds);
            } else if picks.move_target_alias_commit.is_none() {
                synthesized_alias_commit = self
                    .move_target_aliases
                    .iter()
                    .position(|draft| draft.focused);
            }
        }
        self.viewport_focused = viewport_focused;

        // 本帧的生效值在本模块内随点选推进：帧尾结算看到的是点选
        // 应用后的生效值（预设改间隔后，待结算的秒数草稿按新基线
        // 比对作废——与旧宿主在 commit 时现读生效值等价）。interval_now
        // 与 folder_now 的初值即帧首生效值：begin_frame 已把两字段的
        // 基线与快照对齐，基线就是快照。
        let mut interval_now = self.seconds.base;
        let folder_now = self.path.base.clone();

        if let Some(field) = self.enter.take() {
            if self.pending == Some(field) {
                self.pending = None;
            }
            self.settle(field, &folder_now, interval_now, &mut actions);
        }
        if let Some(mode) = picks.mode {
            // 点中已选中的模式不产生动作（旧宿主的同值守卫）。
            if self.mode_now != Some(mode) {
                self.mode_now = Some(mode);
                actions.push(SessionAction::ApplyMode(mode));
            }
        }
        if let Some(animation) = picks.animation {
            // 切换动画点选与播放模式同规：同值守卫，点选后内部推进。
            // 档位只在核心起转场时读取，动画中改档天然下一次生效。
            if self.animation_now != Some(animation) {
                self.animation_now = Some(animation);
                actions.push(SessionAction::ApplyAnimation(animation));
            }
        }
        if let Some(appearance) = picks.appearance {
            // 外观点选与播放模式同规：同值守卫，点选后内部推进。
            if self.appearance_now != Some(appearance) {
                self.appearance_now = Some(appearance);
                actions.push(SessionAction::ApplyAppearance(appearance));
            }
        }
        // 内置画框参数与外观点选同规：逐项同值守卫、点选后内部
        // 推进，顺序为预设 → 框宽 → 卡纸宽。
        if let Some(preset) = picks.frame_preset {
            if self.frame_now.map(|frame| frame.preset) != Some(preset) {
                if let Some(frame) = &mut self.frame_now {
                    frame.preset = preset;
                }
                actions.push(SessionAction::ApplyFramePreset(preset));
            }
        }
        if let Some(width) = picks.frame_width {
            if self.frame_now.map(|frame| frame.frame_width) != Some(width) {
                if let Some(frame) = &mut self.frame_now {
                    frame.frame_width = width;
                }
                actions.push(SessionAction::ApplyFrameWidth(width));
            }
        }
        if let Some(width) = picks.mat_width {
            if self.frame_now.map(|frame| frame.mat_width) != Some(width) {
                if let Some(frame) = &mut self.frame_now {
                    frame.mat_width = width;
                }
                actions.push(SessionAction::ApplyMatWidth(width));
            }
        }
        if let Some(secs) = picks.interval {
            interval_now = secs;
            actions.push(SessionAction::ApplyIntervalPreset(secs));
        }
        if picks.restore_default {
            actions.push(SessionAction::RestoreDefaultGeometry);
        }
        if let Some(target) = picks.autostart {
            actions.push(SessionAction::ApplyAutostart(target));
        }
        if let Some(button) = picks.edge_dock_button {
            let current = self.edge_dock_now.unwrap_or_default();
            let next = current.toggle(button);
            if next != current {
                self.edge_dock_now = Some(next);
                actions.push(SessionAction::ApplyEdgeDock(next));
            }
        }
        if let Some(target) = picks.window_snap {
            // 窗口吸附开关与自启同为即时开关：同值守卫，点选后内部推进。
            if self.window_snap_now != Some(target) {
                self.window_snap_now = Some(target);
                actions.push(SessionAction::ApplyWindowSnap(target));
            }
        }
        // 当前图三项是即时动作：不碰草稿与待结算，只按点选产出动作，
        // 作用对象由宿主执行时按核心当前视图取（与渲染同帧同图）。
        if picks.open_image {
            actions.push(SessionAction::OpenCurrentImage);
        }
        if picks.open_folder {
            actions.push(SessionAction::OpenCurrentFolder);
        }
        if picks.copy_path {
            actions.push(SessionAction::CopyCurrentPath);
        }
        if picks.close {
            self.pending = None;
            self.open = false;
            actions.push(SessionAction::CloseWindow);
            self.enter = None;
            self.blurred = None;
            return actions;
        }
        if picks.rescan {
            self.pending = None;
            actions.push(SessionAction::Rescan);
            self.blurred = None;
            return actions;
        }
        if picks.folder_pick {
            // 与重扫同规：选文件夹是离开草稿的动作，待结算被否决，
            // 草稿文字保留；选定生效后由快照作废重播种（宿主执行
            // PickFolder 走核心的 FolderPickRequested 既有路径）。
            self.pending = None;
            actions.push(SessionAction::PickFolder);
            self.blurred = None;
            return actions;
        }
        if picks.frame_art_pick {
            // 与选文件夹同规：待结算被否决，草稿文字保留（宿主执行
            // PickFrameArt 弹文件选择框，选定后保存路径并重新分析）。
            self.pending = None;
            actions.push(SessionAction::PickFrameArt);
            self.blurred = None;
            return actions;
        }
        if picks.move_target_pick {
            // 与选文件夹、选相框图同规：添加常用移动目录触发系统选择框，
            // 否决待结算，保留已有草稿文字。
            self.pending = None;
            actions.push(SessionAction::PickMoveTarget);
            self.blurred = None;
            return actions;
        }
        // 常用移动目录别名提交：放在关闭与否决动作之后，避免按 Esc/×
        // 关闭或点选弹窗按钮时的顺带失焦误提交草稿；若同帧正在删除该行，
        // 跳过其别名提交。
        if let Some(index) = picks.move_target_alias_commit.or(synthesized_alias_commit) {
            if picks.move_target_remove != Some(index) {
                self.settle_move_target_alias(index, &mut actions);
            }
        }
        if let Some(index) = picks.move_target_up {
            if index > 0 && index < self.move_targets_now.len() {
                self.move_targets_now.swap(index - 1, index);
                self.move_target_aliases.swap(index - 1, index);
                actions.push(SessionAction::MoveTargetUp(index));
            }
        }
        if let Some(index) = picks.move_target_down {
            if index + 1 < self.move_targets_now.len() {
                self.move_targets_now.swap(index, index + 1);
                self.move_target_aliases.swap(index, index + 1);
                actions.push(SessionAction::MoveTargetDown(index));
            }
        }
        if let Some(index) = picks.move_target_remove {
            if index < self.move_targets_now.len() {
                self.move_targets_now.remove(index);
                self.move_target_aliases.remove(index);
                actions.push(SessionAction::RemoveMoveTarget(index));
            }
        }
        if let Some(field) = self.pending.take() {
            self.settle(field, &folder_now, interval_now, &mut actions);
        }
        if let Some(field) = self.blurred.take() {
            if self.pending.is_none() {
                self.pending = Some(field);
            }
        }
        actions
    }

    /// 按快照同步常用移动目录列表与别名基线：按规范化路径逐条匹配，
    /// 外部未改某条别名时保留其正在输入的草稿；外部改了某条别名或增删
    /// 重排时以快照为准更新，绝不回滚外部热同步改动。
    fn sync_move_targets(&mut self, targets: &[MoveTarget]) {
        let mut old = std::mem::take(&mut self.move_target_aliases);
        self.move_target_aliases = targets
            .iter()
            .map(|target| {
                let new_base = target.alias.clone().unwrap_or_default();
                if let Some(pos) = old
                    .iter()
                    .position(|draft| move_target_path_eq(&draft.path, &target.path))
                {
                    let mut draft = old.remove(pos);
                    draft.path = target.path.clone();
                    if draft.base != new_base {
                        draft.base = new_base.clone();
                        draft.text = new_base;
                    }
                    draft
                } else {
                    AliasDraft {
                        path: target.path.clone(),
                        text: new_base.clone(),
                        base: new_base,
                        focused: false,
                    }
                }
            })
            .collect();
        self.move_targets_now = targets.to_vec();
    }

    /// 结算指定常用移动目录的别名草稿：去首尾空白，纯空白回退为 None；
    /// 与基线相同仅整理草稿文本、不产出动作，不同则推进基线并产出动作。
    fn settle_move_target_alias(&mut self, index: usize, actions: &mut Vec<SessionAction>) {
        let Some(draft) = self.move_target_aliases.get_mut(index) else {
            return;
        };
        let normalized = normalize_move_target_alias(Some(&draft.text));
        let normalized_text = normalized.clone().unwrap_or_default();
        draft.text = normalized_text.clone();
        if normalized_text != draft.base {
            draft.base = normalized_text;
            if let Some(target) = self.move_targets_now.get_mut(index) {
                target.alias = normalized.clone();
            }
            actions.push(SessionAction::UpdateMoveTargetAlias {
                index,
                alias: normalized,
            });
        }
    }

    /// 结算一个字段的草稿（内部实现，原 settings_draft 两条结算
    /// 函数的语义）：作废时框里改显生效值；提交时产出动作并把
    /// 基线推进到提交值；同值/解析失败无动作、框里恢复生效值。
    fn settle(
        &mut self,
        field: Field,
        folder_effective: &str,
        interval_effective: i64,
        actions: &mut Vec<SessionAction>,
    ) {
        match field {
            Field::Path => {
                if self.path.base != folder_effective {
                    self.path.text = folder_effective.to_owned();
                    self.path.base = folder_effective.to_owned();
                    return;
                }
                let text = self.path.text.trim().to_owned();
                if text == folder_effective {
                    self.path.text = text;
                } else {
                    self.path.base = text.clone();
                    self.path.text = text.clone();
                    actions.push(SessionAction::CommitFolder(text));
                }
            }
            Field::Seconds => {
                if self.seconds.base != interval_effective {
                    self.seconds.text = interval_effective.to_string();
                    self.seconds.base = interval_effective;
                    return;
                }
                match parse_interval_draft(self.seconds.text.trim()) {
                    Some(value) => {
                        self.seconds.text = value.to_string();
                        self.seconds.base = value;
                        if value != interval_effective {
                            actions.push(SessionAction::CommitInterval(value));
                        }
                    }
                    None => {
                        self.seconds.text = interval_effective.to_string();
                        self.seconds.base = interval_effective;
                    }
                }
            }
        }
    }
}
