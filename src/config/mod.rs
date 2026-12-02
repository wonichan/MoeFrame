//! 配置契约（父规格第 7 节 / 需求第 6 节）：`%APPDATA%\MoeFrame\config.toml` 的读写与修复。
//!
//! 原则：字段级修复——坏字段回退默认并写回，合法手改值与未知键在任何保存中保留；
//! 整个文件不可解析时恢复为合法默认配置，不崩溃。两个 P1 键（`pause_on_hover`、
//! `show_filename`）只保存与修复，不驱动行为；`animation` 已由切换动画专题
//! 工单 01 转正，驱动核心转场。
//!
//! 多实例口径（多实例吸附专题工单 01 + 续播隔离修复）：一份文件加 `[[instances]]`
//! 实例段——每段按实例编号存该实例的 `image_folder`、`window` 几何、`running` 标记
//! 以及跨启动续播状态（`current_image` / `round_seen` / `history`），其余段
//! （recursive / playback / display / general / move_targets）是全局共享设置。
//! `Config` 里的 `image_folder` / `window` / `resume` 永远指本实例那一段；写入纪律
//! 是持跨进程文件锁重读磁盘当前文档，只改自己那一段与全局段中本次确实改动的键，
//! 并经同目录临时文件原子替换落盘，禁止凭内存副本整文件覆写。老配置没有实例段或
//! 续播状态仍在 `[general]` 时自动迁移一次并清理旧键。

mod repair;
mod store;

pub use store::ConfigStore;

use crate::{edge_dock::EdgeDock, window_geom::Insets};

pub const MIN_INTERVAL_SECS: i64 = 3;
pub const MAX_INTERVAL_SECS: i64 = 99_999_999;

pub const DEFAULT_INTERVAL_SECS: i64 = 30;

/// 框宽 / 卡纸宽两个滑杆的共同范围（逻辑 px，V2 相框外观专题
/// 工单 02）：0..=40，卡纸可为 0。
pub const MAX_LAYER_WIDTH: f32 = 40.0;
/// 框宽默认值（逻辑 px）：spec 定案的初始裱法，真机再校准。
pub const DEFAULT_FRAME_WIDTH: f32 = 14.0;
/// 卡纸宽默认值（逻辑 px）：同上。
pub const DEFAULT_MAT_WIDTH: f32 = 18.0;

/// 秒数草稿的提交解析（工单 19）：与配置读取修复是两套规则——解析失败
/// （空白、小数、非数字）返回 None，调用方保留上次有效值，绝不回退默认
/// 30；能读成整数但越界的钳制到 [MIN_INTERVAL_SECS, MAX_INTERVAL_SECS]。
/// 入参须已去掉首尾空白。超 i64 位数的纯数字串仍按整数论，按符号钳制。
pub fn parse_interval_draft(text: &str) -> Option<i64> {
    if text.is_empty() {
        return None;
    }
    match text.parse::<i64>() {
        Ok(value) => Some(value.clamp(MIN_INTERVAL_SECS, MAX_INTERVAL_SECS)),
        Err(_) => {
            let digits = text
                .strip_prefix('+')
                .or_else(|| text.strip_prefix('-'))
                .unwrap_or(text);
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                if text.starts_with('-') {
                    Some(MIN_INTERVAL_SECS)
                } else {
                    Some(MAX_INTERVAL_SECS)
                }
            } else {
                None
            }
        }
    }
}

const DEFAULT_TEMPLATE: &str = "\
# MoeFrame 配置文件 —— 程序自动维护，也可手动编辑（重启生效）
recursive = true

[window]
width = 480
height = 320

[playback]
mode = \"random\"
interval_secs = 30
pause_on_hover = true
animation = \"curl\"

[display]
show_filename = false
appearance = \"builtin\"
frame_preset = \"walnut\"
frame_width = 14.0
mat_width = 18.0

[general]
autostart = false
window_snap = true
edge_dock = \"off\"
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackMode {
    Sequential,
    Random,
}

impl PlaybackMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PlaybackMode::Sequential => "sequential",
            PlaybackMode::Random => "random",
        }
    }
}

/// 切换动画（`animation` 配置键，切换动画专题工单 01 转正）：8 档，
/// 默认卷页。核心按档位驱动转场；`Random` 由核心在每次转场开始时抽成
/// 具体动画，存盘只记档位本身。`Fade`（淡化）是 2026-11-23 收编合并
/// 从对方交叉淡化收编的一档（工单 05）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animation {
    None,
    Curl,
    Blinds,
    Ink,
    Card,
    Pixel,
    Fade,
    Random,
}

impl Animation {
    pub fn as_str(self) -> &'static str {
        match self {
            Animation::None => "none",
            Animation::Curl => "curl",
            Animation::Blinds => "blinds",
            Animation::Ink => "ink",
            Animation::Card => "card",
            Animation::Pixel => "pixel",
            Animation::Fade => "fade",
            Animation::Random => "random",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowConfig {
    pub x: Option<i64>,
    pub y: Option<i64>,
    pub width: u32,
    pub height: u32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: 480,
            height: 320,
        }
    }
}

/// 一个实例段的跨启动续播状态（ADR-0002 / 多实例隔离）：当前图、本轮进度与
/// 实际历史（最近 512 条）。每个相框实例独立读写自己段内的续播状态，避免多开
/// 时不同相框切图互相覆写导致重启后从头开始。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResumeConfig {
    /// 上次成功显示的图片（工单 13 跨启动恢复）。
    pub current_image: Option<String>,
    /// 本轮进度：本轮成功显示过的路径（工单 13，与历史分开保存，ADR-0002）。
    pub round_seen: Vec<String>,
    /// 实际历史：成功显示顺序，最近 512 条（工单 13）。
    pub history: Vec<String>,
}

impl ResumeConfig {
    pub fn is_empty(&self) -> bool {
        self.current_image.is_none() && self.round_seen.is_empty() && self.history.is_empty()
    }
}

/// 一个实例段的落盘内容（多实例吸附专题工单 01 + 续播隔离）：编号、图库、
/// 窗口几何、在运行标记与续播状态。全局共享设置不在段里，仍在 `Config` 的其余字段。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceConfig {
    pub number: u32,
    pub image_folder: Option<String>,
    pub window: WindowConfig,
    /// 「在运行」标记（多实例吸附专题工单 04）：实例启动置位、正常
    /// 退出清除，崩溃残留不清；1 号实例启动时据它（配合编号锁的存
    /// 活判断）决定自启恢复要拉起哪些编号。缺失按 false 处理。
    pub running: bool,
    /// 本实例的跨启动续播状态（当前图、本轮进度、历史）。
    pub resume: ResumeConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackConfig {
    pub mode: PlaybackMode,
    pub interval_secs: i64,
    /// P1：只保存，不驱动行为。
    pub pause_on_hover: bool,
    /// 切换动画档位（切换动画专题工单 01）：核心状态镜像，核心为准。
    pub animation: Animation,
}

/// 外观模式（`appearance` 配置键，V2 相框外观专题工单 01）：极简 /
/// 内置画框 / 自定义相框图三选一，默认内置画框。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearanceMode {
    Minimal,
    Builtin,
    Custom,
}

impl AppearanceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AppearanceMode::Minimal => "minimal",
            AppearanceMode::Builtin => "builtin",
            AppearanceMode::Custom => "custom",
        }
    }

    /// 本模式自身的静态四边内距：内置画框按画框参数供给——
    /// 单边 = 框宽 + 卡纸宽、四边相等（工单 02）；极简恒全 0；
    /// 自定义相框图无静态内距（全 0），其生效内距由宿主
    /// effective_insets 在分析成功时换成检测结果（工单 03）。
    pub fn insets(self, frame: BuiltinFrame) -> Insets {
        match self {
            AppearanceMode::Builtin => {
                let side = frame.frame_width + frame.mat_width;
                Insets {
                    left: side,
                    top: side,
                    right: side,
                    bottom: side,
                }
            }
            AppearanceMode::Minimal | AppearanceMode::Custom => Insets::ZERO,
        }
    }
}

/// 框体预设（`frame_preset` 配置键，V2 相框外观专题工单 02）：
/// 胡桃木 / 原木 / 黑 / 白四款；颜色与简易木纹质感由宿主绘制层
/// 合成，不引入图片素材。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramePreset {
    Walnut,
    Oak,
    Black,
    White,
}

impl FramePreset {
    pub fn as_str(self) -> &'static str {
        match self {
            FramePreset::Walnut => "walnut",
            FramePreset::Oak => "oak",
            FramePreset::Black => "black",
            FramePreset::White => "white",
        }
    }
}

/// 内置画框参数（`frame_preset` / `frame_width` / `mat_width`
/// 配置键，V2 相框外观专题工单 02）：框体预设与框宽、卡纸宽
/// 两个滑杆值（逻辑 px，各 0..=MAX_LAYER_WIDTH，卡纸可为 0）；
/// 单边内距 = 框宽 + 卡纸宽。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuiltinFrame {
    pub preset: FramePreset,
    pub frame_width: f32,
    pub mat_width: f32,
}

impl Default for BuiltinFrame {
    fn default() -> Self {
        Self {
            preset: FramePreset::Walnut,
            frame_width: DEFAULT_FRAME_WIDTH,
            mat_width: DEFAULT_MAT_WIDTH,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayConfig {
    /// P1：只保存，不驱动行为。
    pub show_filename: bool,
    /// 外观模式（V2 相框外观专题工单 01）。
    pub appearance: AppearanceMode,
    /// 内置画框参数（V2 相框外观专题工单 02）。
    pub frame: BuiltinFrame,
    /// 自定义相框图的路径（V2 相框外观专题工单 03）：只存路径、
    /// 不复制文件（与图库文件夹同一口径），内容每次启动与切换
    /// 时重新分析。
    pub frame_art: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneralConfig {
    pub autostart: bool,
    /// 窗口吸附全局开关（多实例吸附专题工单 02）：默认开；关掉后
    /// 松手不做任何吸附计算与落位（跨实例实时同步归工单 04，本
    /// 字段只按本进程启动/重读到的值生效）。
    pub window_snap: bool,
    /// 贴边停靠全局模式（贴边停靠专题工单 01）：默认关闭；全实例
    /// 共享并经全局同步只读热同步。
    pub edge_dock: EdgeDock,
}

/// 常用移动目录条目（图片整理专题工单 02）：全局共享，按配置顺序
/// 展示在相框右键「移动图片」子菜单与设置窗中；`alias` 为空时由
/// 展示层按目录名（含重名上级消歧）生成显示文案。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveTarget {
    pub path: String,
    pub alias: Option<String>,
}

/// 规范化常用移动目录路径用于去重与相等比较（单一出处委托给
/// `crate::image_ops::normalize_path_key`：Windows 大小写不敏感、
/// 统一斜杠方向、兼容 `\\?\` 与 `\\?\UNC\` 前缀、折叠重复斜杠与
/// `.`/`..`、去掉非根目录的尾部路径分隔符）。
pub fn normalize_move_target_path(path: &str) -> String {
    crate::image_ops::normalize_path_key(path)
}

/// 两条常用移动目录路径在 Windows 规范化口径下是否指代同一目录。
pub fn move_target_path_eq(a: &str, b: &str) -> bool {
    normalize_move_target_path(a) == normalize_move_target_path(b)
}

/// 清洗常用移动目录的自定义别名：去首尾空白，空串或纯空白返回 None。
pub fn normalize_move_target_alias(alias: Option<&str>) -> Option<String> {
    alias
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// 按规范化路径去重追加常用移动目录（供右键「选择其他目录…」与
/// 设置窗「添加目录…」共用）：空路径或与已有条目路径等价时不追加
/// 并返回 false；成功追加到末尾返回 true。
pub fn append_move_target(targets: &mut Vec<MoveTarget>, path: &str, alias: Option<&str>) -> bool {
    let trimmed_path = path.trim();
    if trimmed_path.is_empty() {
        return false;
    }
    let key = normalize_move_target_path(trimmed_path);
    if targets
        .iter()
        .any(|existing| normalize_move_target_path(&existing.path) == key)
    {
        return false;
    }
    targets.push(MoveTarget {
        path: trimmed_path.to_owned(),
        alias: normalize_move_target_alias(alias),
    });
    true
}

/// 清洗一份常用移动目录列表：丢弃空或纯空白路径、裁剪路径与别名
/// 首尾空白（纯空白别名清为 None）、按规范化路径去重并保留先出现项。
pub fn sanitize_move_targets(targets: &[MoveTarget]) -> Vec<MoveTarget> {
    let mut cleaned = Vec::with_capacity(targets.len());
    for target in targets {
        append_move_target(&mut cleaned, &target.path, target.alias.as_deref());
    }
    cleaned
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// 本实例的图库：取自本实例的实例段，不是全局字段。
    pub image_folder: Option<String>,
    pub recursive: bool,
    /// 本实例的窗口几何：取自本实例的实例段。
    pub window: WindowConfig,
    /// 本实例的跨启动续播状态：取自本实例的实例段，与图库同口径隔离。
    pub resume: ResumeConfig,
    /// 本进程的实例编号（身份）：本配置视图所属的实例段编号。
    pub instance_number: u32,
    /// 全部实例段的快照（含本实例段）：供宿主找上一扇的位置等
    /// 只读用途；写回永远只改本实例段，不经这份快照落盘。
    pub instances: Vec<InstanceConfig>,
    pub playback: PlaybackConfig,
    pub display: DisplayConfig,
    pub general: GeneralConfig,
    /// 常用移动目录列表（图片整理专题工单 02）：全局共享，对应顶层
    /// `[[move_targets]]` 表数组；老配置缺失此段时默认为空向量。
    pub move_targets: Vec<MoveTarget>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            image_folder: None,
            recursive: true,
            window: WindowConfig::default(),
            resume: ResumeConfig::default(),
            instance_number: 1,
            instances: vec![InstanceConfig {
                number: 1,
                image_folder: None,
                window: WindowConfig::default(),
                running: false,
                resume: ResumeConfig::default(),
            }],
            playback: PlaybackConfig {
                mode: PlaybackMode::Random,
                interval_secs: DEFAULT_INTERVAL_SECS,
                pause_on_hover: true,
                animation: Animation::Curl,
            },
            display: DisplayConfig {
                show_filename: false,
                appearance: AppearanceMode::Builtin,
                frame: BuiltinFrame::default(),
                frame_art: None,
            },
            general: GeneralConfig {
                autostart: false,
                window_snap: true,
                edge_dock: EdgeDock::OFF,
            },
            move_targets: Vec::new(),
        }
    }
}
