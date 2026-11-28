//! 贴边停靠纯逻辑模块（贴边停靠专题工单 01 / 02）：9 态停靠模式、
//! 设置窗 5 按钮点选转换状态机、配置编解码、窗口吸附休眠裁决
//! 与物理像素单/多相框停靠求解。
//!
//! 本模块不依赖任何 GUI 或 Win32 系统调用，全部规则以纯函数表达。

use crate::snap::WindowRect;

/// 主轴位置顺排时的同位容差（物理像素）：差异在此范围内按实例编号升序兜底。
pub const POSITION_TIE_TOLERANCE: f32 = 1.0;

/// 折列/折行纵深分带容差（物理像素）：包容 DPI 舍入引起的 1~2px 外沿微差。
const BAND_TOLERANCE: f32 = 2.0;

/// 溢出判定的浮点容差（物理像素），避免整数像素边界被微小舍入误差误折行。
const FIT_EPSILON: f32 = 1e-3;

/// 水平停靠方向：无 / 靠左 / 靠右（互斥）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HorizontalDock {
    #[default]
    None,
    Left,
    Right,
}

/// 垂直停靠方向：无 / 靠上 / 靠下（互斥）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VerticalDock {
    #[default]
    None,
    Top,
    Bottom,
}

/// 贴边停靠 9 态值类型：水平 3 态 × 垂直 3 态，覆盖「关闭」、
/// 四单边（左 / 右 / 上 / 下）与四角落（左上 / 右上 / 左下 / 右下）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EdgeDock {
    pub horizontal: HorizontalDock,
    pub vertical: VerticalDock,
}

/// 设置窗「贴边停靠」分组的 5 个即时切换按钮。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgeDockButton {
    Off,
    Left,
    Right,
    Top,
    Bottom,
}

impl EdgeDock {
    pub const OFF: Self = Self {
        horizontal: HorizontalDock::None,
        vertical: VerticalDock::None,
    };
    pub const LEFT: Self = Self {
        horizontal: HorizontalDock::Left,
        vertical: VerticalDock::None,
    };
    pub const RIGHT: Self = Self {
        horizontal: HorizontalDock::Right,
        vertical: VerticalDock::None,
    };
    pub const TOP: Self = Self {
        horizontal: HorizontalDock::None,
        vertical: VerticalDock::Top,
    };
    pub const BOTTOM: Self = Self {
        horizontal: HorizontalDock::None,
        vertical: VerticalDock::Bottom,
    };
    pub const TOP_LEFT: Self = Self {
        horizontal: HorizontalDock::Left,
        vertical: VerticalDock::Top,
    };
    pub const TOP_RIGHT: Self = Self {
        horizontal: HorizontalDock::Right,
        vertical: VerticalDock::Top,
    };
    pub const BOTTOM_LEFT: Self = Self {
        horizontal: HorizontalDock::Left,
        vertical: VerticalDock::Bottom,
    };
    pub const BOTTOM_RIGHT: Self = Self {
        horizontal: HorizontalDock::Right,
        vertical: VerticalDock::Bottom,
    };

    pub const fn new(horizontal: HorizontalDock, vertical: VerticalDock) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }

    pub const fn is_active(self) -> bool {
        !matches!(
            (self.horizontal, self.vertical),
            (HorizontalDock::None, VerticalDock::None)
        )
    }

    /// 指定按钮在设置窗中是否处于选中高亮态。
    pub const fn is_button_selected(self, button: EdgeDockButton) -> bool {
        match button {
            EdgeDockButton::Off => !self.is_active(),
            EdgeDockButton::Left => matches!(self.horizontal, HorizontalDock::Left),
            EdgeDockButton::Right => matches!(self.horizontal, HorizontalDock::Right),
            EdgeDockButton::Top => matches!(self.vertical, VerticalDock::Top),
            EdgeDockButton::Bottom => matches!(self.vertical, VerticalDock::Bottom),
        }
    }

    /// 5 按钮互斥/组合/再点取消状态机：
    /// - 点「关闭」直接归零；
    /// - 点已激活方向时取消该轴（正交轴也为无时自动回到关闭）；
    /// - 点未激活方向时设置该轴（覆盖对立方向）并保留正交轴。
    pub const fn toggle(self, button: EdgeDockButton) -> Self {
        match button {
            EdgeDockButton::Off => Self::OFF,
            EdgeDockButton::Left => Self::new(
                match self.horizontal {
                    HorizontalDock::Left => HorizontalDock::None,
                    _ => HorizontalDock::Left,
                },
                self.vertical,
            ),
            EdgeDockButton::Right => Self::new(
                match self.horizontal {
                    HorizontalDock::Right => HorizontalDock::None,
                    _ => HorizontalDock::Right,
                },
                self.vertical,
            ),
            EdgeDockButton::Top => Self::new(
                self.horizontal,
                match self.vertical {
                    VerticalDock::Top => VerticalDock::None,
                    _ => VerticalDock::Top,
                },
            ),
            EdgeDockButton::Bottom => Self::new(
                self.horizontal,
                match self.vertical {
                    VerticalDock::Bottom => VerticalDock::None,
                    _ => VerticalDock::Bottom,
                },
            ),
        }
    }

    /// 规范配置字符串编码。
    pub const fn as_str(self) -> &'static str {
        match (self.horizontal, self.vertical) {
            (HorizontalDock::None, VerticalDock::None) => "off",
            (HorizontalDock::Left, VerticalDock::None) => "left",
            (HorizontalDock::Right, VerticalDock::None) => "right",
            (HorizontalDock::None, VerticalDock::Top) => "top",
            (HorizontalDock::None, VerticalDock::Bottom) => "bottom",
            (HorizontalDock::Left, VerticalDock::Top) => "top_left",
            (HorizontalDock::Right, VerticalDock::Top) => "top_right",
            (HorizontalDock::Left, VerticalDock::Bottom) => "bottom_left",
            (HorizontalDock::Right, VerticalDock::Bottom) => "bottom_right",
        }
    }

    /// 规范配置字符串严格解码；非法字符串返回 None 交由配置层回退修复。
    pub fn from_config_str(raw: &str) -> Option<Self> {
        match raw {
            "off" => Some(Self::OFF),
            "left" => Some(Self::LEFT),
            "right" => Some(Self::RIGHT),
            "top" => Some(Self::TOP),
            "bottom" => Some(Self::BOTTOM),
            "top_left" => Some(Self::TOP_LEFT),
            "top_right" => Some(Self::TOP_RIGHT),
            "bottom_left" => Some(Self::BOTTOM_LEFT),
            "bottom_right" => Some(Self::BOTTOM_RIGHT),
            _ => None,
        }
    }
}

/// 窗口吸附当前是否实际生效：贴边停靠开启期间窗口吸附自动休眠，
/// 不改写配置中保存的 `window_snap` 偏好。
pub const fn effective_window_snap(window_snap: bool, dock: EdgeDock) -> bool {
    window_snap && !dock.is_active()
}

/// 相框右键菜单「脱离吸附组」当前是否可见：贴边停靠开启期间隐藏。
pub const fn snap_detach_menu_visible(snap_detach_available: bool, dock: EdgeDock) -> bool {
    snap_detach_available && !dock.is_active()
}

/// 多相框贴边停靠求解的单窗输入事实（全程物理像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockFrameInput {
    /// 窗口身份标识（宿主传入 HWND 整数值）。
    pub id: u64,
    /// 实例编号（位置相同时按升序兜底）。
    pub instance_number: u32,
    /// 所在显示器矩形（物理 `rcMonitor`，按屏独立分组）。
    pub monitor: WindowRect,
    /// 所在显示器工作区（物理 `rcWork`，已扣除任务栏）。
    pub work_area: WindowRect,
    /// 当前或即将生效的目标外框物理矩形（输出保持其宽高不变）。
    pub rect: WindowRect,
    /// 用于排布定序的基准矩形（改尺寸重排时传变尺寸前矩形，防增长越位）。
    pub sort_rect: WindowRect,
}

/// 多相框排布定序策略（供改设置、改尺寸保序、拖放松手换序及新开入队共用）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DockOrderMode {
    /// 按主轴当前位置顺排（首次开启、切换停靠方向）：同位按实例编号升序兜底。
    ByPosition,
    /// 尺寸变化与稳态重排保序：按既有纵深带（列/行）与主轴位置保持相对次序。
    PreserveOrder,
    /// 拖动松手换序：移除被拖相框后对其余相框保序，再按落点副轴就近选带、
    /// 主轴中心坐标插入该带（单边排头落在首位时随之平移自由轴起点）。
    DragReorder {
        dragged_id: u64,
        drop_rect: WindowRect,
    },
    /// 新开相框入队：对其余相框保序后直接附加到该显示器队伍末尾。
    AppendEnd { appended_id: u64 },
}

/// 单窗贴边停靠求解输出：窗口身份与目标物理外框矩形（尺寸不变）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockPlacement {
    pub id: u64,
    pub rect: WindowRect,
}

/// 模态拖动/缩放手势种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureKind {
    Move,
    Resize,
}

/// 模态手势完成后的纯重排输入（物理像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GestureRelayoutInput {
    pub dragged_id: u64,
    pub dragged_instance_number: u32,
    pub kind: GestureKind,
    pub cancelled: bool,
    pub start_rect: WindowRect,
    pub final_rect: WindowRect,
    pub source_monitor: WindowRect,
    pub target_monitor: WindowRect,
    pub target_work_area: WindowRect,
}

/// 启动首帧入队定序策略（纯判定，不含窗口句柄）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupDockOrder {
    /// 按当前坐标顺排（恢复启动或 1 号冷启动无活伙伴）。
    ByPosition,
    /// 新开相框直接追加到所在屏队尾。
    AppendEnd,
}

/// 贴边停靠开启时启动首帧的入队策略：
/// - 恢复启动（`--instance <N>`）或 1 号冷启动（无活伙伴）按位置恢复既有顺序；
/// - 非恢复启动且已有活伙伴或非 1 号新开（双击程序 / 托盘「新建相框」）直接排入队尾。
pub const fn startup_order_mode(
    is_recovered_launch: bool,
    has_live_partners_at_launch: bool,
    instance_number: u32,
) -> StartupDockOrder {
    if !is_recovered_launch && (has_live_partners_at_launch || instance_number > 1) {
        StartupDockOrder::AppendEnd
    } else {
        StartupDockOrder::ByPosition
    }
}

/// 规划拖动/缩放手势完成后的跨屏或同屏重排：
/// - 停靠未激活或手势取消（如 Esc）时返回空，保持原位与队序不动；
/// - `Move` 在目标屏按落点中心插队换序，跨屏时同时重排源屏其余相框补位；
/// - `Resize` 同屏以 `start_rect` 保序（防拖边缩放越位），跨屏时同样补位源屏。
pub fn plan_gesture_relayout(
    dock: EdgeDock,
    frames: &[DockFrameInput],
    gesture: GestureRelayoutInput,
) -> Vec<DockPlacement> {
    if !dock.is_active() || gesture.cancelled {
        return Vec::new();
    }

    let mut target_inputs: Vec<DockFrameInput> = frames
        .iter()
        .copied()
        .filter(|item| {
            item.id != gesture.dragged_id && monitor_key_eq(item.monitor, gesture.target_monitor)
        })
        .collect();
    let cross_monitor = !monitor_key_eq(gesture.source_monitor, gesture.target_monitor);
    let dragged_sort_rect = match gesture.kind {
        GestureKind::Move => gesture.final_rect,
        GestureKind::Resize if cross_monitor => gesture.final_rect,
        GestureKind::Resize => gesture.start_rect,
    };
    target_inputs.push(DockFrameInput {
        id: gesture.dragged_id,
        instance_number: gesture.dragged_instance_number,
        monitor: gesture.target_monitor,
        work_area: gesture.target_work_area,
        rect: gesture.final_rect,
        sort_rect: dragged_sort_rect,
    });
    let target_order = match gesture.kind {
        GestureKind::Move => DockOrderMode::DragReorder {
            dragged_id: gesture.dragged_id,
            drop_rect: gesture.final_rect,
        },
        GestureKind::Resize => DockOrderMode::PreserveOrder,
    };
    let mut placements = solve_multi_frame(dock, &target_inputs, target_order);

    if cross_monitor {
        let source_inputs: Vec<DockFrameInput> = frames
            .iter()
            .copied()
            .filter(|item| {
                item.id != gesture.dragged_id
                    && monitor_key_eq(item.monitor, gesture.source_monitor)
            })
            .collect();
        if !source_inputs.is_empty() {
            placements.extend(solve_multi_frame(
                dock,
                &source_inputs,
                DockOrderMode::PreserveOrder,
            ));
        }
    }

    placements
}

/// 将给定尺寸与目标左上角钳制进工作区边界内（0 像素边界；窗口大于
/// 工作区时退守工作区起始边，防飞出屏幕外）。供单窗与多窗求解共用。
pub fn clamp_pos_to_work_area(pos: [f32; 2], size: [f32; 2], work_area: WindowRect) -> [f32; 2] {
    let max_x = (work_area.right - size[0]).max(work_area.left);
    let max_y = (work_area.bottom - size[1]).max(work_area.top);
    [
        pos[0].clamp(work_area.left, max_x),
        pos[1].clamp(work_area.top, max_y),
    ]
}

/// 单相框物理像素贴边停靠求解：直接复用多相框求解核心，保证单/多窗口径唯一。
pub fn solve_single_frame(dock: EdgeDock, frame: WindowRect, work_area: WindowRect) -> WindowRect {
    let input = DockFrameInput {
        id: 0,
        instance_number: 1,
        monitor: work_area,
        work_area,
        rect: frame,
        sort_rect: frame,
    };
    solve_multi_frame(dock, &[input], DockOrderMode::ByPosition)
        .into_iter()
        .next()
        .map_or(frame, |placement| placement.rect)
}

/// 多相框物理像素贴边停靠求解：
/// - 关闭状态保持各相框当前矩形不变；
/// - 按 `monitor` 分屏独立成队，绝不跨屏拉拽；
/// - 单边沿工作区对应边起排，总长放得下时取排头自由轴起点并整体回推，
///   总长超工作区时退回端边并向屏内 0px 折列/折行；
/// - 四角落左右边优先竖排（顶角往下 / 底角往上），满列向屏内 0px 折列；
/// - 绝不缩小任何相框尺寸，极端溢出时钳制在工作区边界内。
pub fn solve_multi_frame(
    dock: EdgeDock,
    inputs: &[DockFrameInput],
    order: DockOrderMode,
) -> Vec<DockPlacement> {
    if inputs.is_empty() {
        return Vec::new();
    }
    if !dock.is_active() {
        return inputs
            .iter()
            .map(|input| DockPlacement {
                id: input.id,
                rect: input.rect,
            })
            .collect();
    }

    let mut groups: Vec<(WindowRect, Vec<DockFrameInput>)> = Vec::new();
    for input in inputs {
        if let Some((_, group)) = groups
            .iter_mut()
            .find(|(monitor, _)| monitor_key_eq(*monitor, input.monitor))
        {
            group.push(*input);
        } else {
            groups.push((input.monitor, vec![*input]));
        }
    }

    let mut out = Vec::with_capacity(inputs.len());
    for (_, mut group) in groups {
        let work_area = group[0].work_area;
        sort_monitor_group(dock, &mut group, order);
        out.extend(pack_monitor_group(dock, &group, work_area));
    }
    out
}

pub fn monitor_key_eq(a: WindowRect, b: WindowRect) -> bool {
    a.left.to_bits() == b.left.to_bits()
        && a.top.to_bits() == b.top.to_bits()
        && a.right.to_bits() == b.right.to_bits()
        && a.bottom.to_bits() == b.bottom.to_bits()
}

#[derive(Clone, Copy)]
enum LayoutAxis {
    VerticalTopDown,
    VerticalBottomUp,
    HorizontalLeftRight,
}

fn layout_axis(dock: EdgeDock) -> LayoutAxis {
    match (dock.horizontal, dock.vertical) {
        (HorizontalDock::None, VerticalDock::Top | VerticalDock::Bottom) => {
            LayoutAxis::HorizontalLeftRight
        }
        (_, VerticalDock::Bottom) => LayoutAxis::VerticalBottomUp,
        _ => LayoutAxis::VerticalTopDown,
    }
}

fn is_single_edge(dock: EdgeDock) -> bool {
    matches!(
        (dock.horizontal, dock.vertical),
        (
            HorizontalDock::None,
            VerticalDock::Top | VerticalDock::Bottom
        ) | (
            HorizontalDock::Left | HorizontalDock::Right,
            VerticalDock::None
        )
    )
}

fn primary_key(dock: EdgeDock, rect: WindowRect) -> f32 {
    match layout_axis(dock) {
        LayoutAxis::VerticalTopDown => rect.top,
        LayoutAxis::VerticalBottomUp => -rect.bottom,
        LayoutAxis::HorizontalLeftRight => rect.left,
    }
}

fn band_key(dock: EdgeDock, rect: WindowRect) -> f32 {
    match layout_axis(dock) {
        LayoutAxis::HorizontalLeftRight => match dock.vertical {
            VerticalDock::Bottom => -rect.bottom,
            _ => rect.top,
        },
        LayoutAxis::VerticalTopDown | LayoutAxis::VerticalBottomUp => match dock.horizontal {
            HorizontalDock::Right => -rect.right,
            _ => rect.left,
        },
    }
}

fn primary_center_key(dock: EdgeDock, rect: WindowRect) -> f32 {
    match layout_axis(dock) {
        LayoutAxis::VerticalTopDown => (rect.top + rect.bottom) * 0.5,
        LayoutAxis::VerticalBottomUp => -((rect.top + rect.bottom) * 0.5),
        LayoutAxis::HorizontalLeftRight => (rect.left + rect.right) * 0.5,
    }
}

fn secondary_span(dock: EdgeDock, rect: WindowRect) -> (f32, f32) {
    match layout_axis(dock) {
        LayoutAxis::HorizontalLeftRight => (rect.top, rect.bottom),
        LayoutAxis::VerticalTopDown | LayoutAxis::VerticalBottomUp => (rect.left, rect.right),
    }
}

fn secondary_center(dock: EdgeDock, rect: WindowRect) -> f32 {
    let (min_s, max_s) = secondary_span(dock, rect);
    (min_s + max_s) * 0.5
}

fn band_ranges(dock: EdgeDock, group: &[DockFrameInput]) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < group.len() {
        let anchor = band_key(dock, group[start].sort_rect);
        let mut end = start + 1;
        while end < group.len() && (band_key(dock, group[end].sort_rect) - anchor) <= BAND_TOLERANCE
        {
            end += 1;
        }
        ranges.push(start..end);
        start = end;
    }
    ranges
}

fn band_secondary_center(dock: EdgeDock, band: &[DockFrameInput]) -> f32 {
    let mut min_s = f32::INFINITY;
    let mut max_s = f32::NEG_INFINITY;
    for item in band {
        let (a, b) = secondary_span(dock, item.sort_rect);
        min_s = min_s.min(a);
        max_s = max_s.max(b);
    }
    (min_s + max_s) * 0.5
}

fn sort_monitor_group(dock: EdgeDock, group: &mut Vec<DockFrameInput>, order: DockOrderMode) {
    match order {
        DockOrderMode::ByPosition => sort_by_primary_bucketed(dock, group),
        DockOrderMode::PreserveOrder => {
            group.sort_by(|a, b| {
                band_key(dock, a.sort_rect)
                    .total_cmp(&band_key(dock, b.sort_rect))
                    .then_with(|| {
                        primary_key(dock, a.sort_rect).total_cmp(&primary_key(dock, b.sort_rect))
                    })
                    .then_with(|| a.instance_number.cmp(&b.instance_number))
                    .then_with(|| a.id.cmp(&b.id))
            });
            for range in band_ranges(dock, group) {
                sort_by_primary_bucketed(dock, &mut group[range]);
            }
        }
        DockOrderMode::DragReorder {
            dragged_id,
            drop_rect,
        } => {
            let Some(pos) = group.iter().position(|item| item.id == dragged_id) else {
                sort_monitor_group(dock, group, DockOrderMode::PreserveOrder);
                return;
            };
            let mut dragged = group.remove(pos);
            dragged.sort_rect = drop_rect;
            if group.is_empty() {
                group.push(dragged);
                return;
            }
            sort_monitor_group(dock, group, DockOrderMode::PreserveOrder);
            let bands = band_ranges(dock, group);
            let drop_sec = secondary_center(dock, drop_rect);
            let target_band = bands
                .into_iter()
                .min_by(|a, b| {
                    let dist_a = (drop_sec - band_secondary_center(dock, &group[a.clone()])).abs();
                    let dist_b = (drop_sec - band_secondary_center(dock, &group[b.clone()])).abs();
                    dist_a.total_cmp(&dist_b)
                })
                .unwrap_or(0..group.len());
            let drop_primary = primary_center_key(dock, drop_rect);
            let insert_offset = group[target_band.clone()]
                .iter()
                .position(|existing| {
                    drop_primary
                        .total_cmp(&primary_center_key(dock, existing.sort_rect))
                        .then_with(|| dragged.instance_number.cmp(&existing.instance_number))
                        .then_with(|| dragged.id.cmp(&existing.id))
                        == std::cmp::Ordering::Less
                })
                .unwrap_or(target_band.len());
            group.insert(target_band.start + insert_offset, dragged);
        }
        DockOrderMode::AppendEnd { appended_id } => {
            let Some(pos) = group.iter().position(|item| item.id == appended_id) else {
                sort_monitor_group(dock, group, DockOrderMode::PreserveOrder);
                return;
            };
            let appended = group.remove(pos);
            sort_monitor_group(dock, group, DockOrderMode::PreserveOrder);
            group.push(appended);
        }
    }
}

fn sort_by_primary_bucketed(dock: EdgeDock, slice: &mut [DockFrameInput]) {
    slice.sort_by(|a, b| {
        primary_key(dock, a.sort_rect)
            .total_cmp(&primary_key(dock, b.sort_rect))
            .then_with(|| a.instance_number.cmp(&b.instance_number))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut start = 0;
    while start < slice.len() {
        let anchor = primary_key(dock, slice[start].sort_rect);
        let mut end = start + 1;
        while end < slice.len()
            && (primary_key(dock, slice[end].sort_rect) - anchor) <= POSITION_TIE_TOLERANCE
        {
            end += 1;
        }
        slice[start..end].sort_by(|a, b| {
            a.instance_number
                .cmp(&b.instance_number)
                .then_with(|| a.id.cmp(&b.id))
        });
        start = end;
    }
}

fn pack_monitor_group(
    dock: EdgeDock,
    sorted: &[DockFrameInput],
    work_area: WindowRect,
) -> Vec<DockPlacement> {
    let axis = layout_axis(dock);
    let horizontal_primary = matches!(axis, LayoutAxis::HorizontalLeftRight);
    let reverse_primary = matches!(axis, LayoutAxis::VerticalBottomUp);
    let from_far_secondary = if horizontal_primary {
        matches!(dock.vertical, VerticalDock::Bottom)
    } else {
        matches!(dock.horizontal, HorizontalDock::Right)
    };
    let (work_p_min, work_p_max, work_s_min, work_s_max) = if horizontal_primary {
        (
            work_area.left,
            work_area.right,
            work_area.top,
            work_area.bottom,
        )
    } else {
        (
            work_area.top,
            work_area.bottom,
            work_area.left,
            work_area.right,
        )
    };
    let work_p_len = (work_p_max - work_p_min).max(0.0);
    let total_p_len: f32 = sorted
        .iter()
        .map(|item| {
            if horizontal_primary {
                item.rect.width()
            } else {
                item.rect.height()
            }
        })
        .sum();

    let reset_primary = if reverse_primary {
        work_p_max
    } else {
        work_p_min
    };
    let mut cursor_p =
        if !reverse_primary && is_single_edge(dock) && total_p_len <= work_p_len + FIT_EPSILON {
            let lead = if horizontal_primary {
                sorted[0].sort_rect.left
            } else {
                sorted[0].sort_rect.top
            };
            let max_start = (work_p_max - total_p_len).max(work_p_min);
            lead.clamp(work_p_min, max_start)
        } else {
            reset_primary
        };

    let mut band_edge = if from_far_secondary {
        work_s_max
    } else {
        work_s_min
    };
    let mut band_max_s = 0.0_f32;
    let mut band_count = 0usize;
    let mut placements = Vec::with_capacity(sorted.len());

    for item in sorted {
        let size = [item.rect.width(), item.rect.height()];
        let (p_len, s_len) = if horizontal_primary {
            (size[0], size[1])
        } else {
            (size[1], size[0])
        };
        let overflows = if reverse_primary {
            cursor_p - p_len < work_p_min - FIT_EPSILON
        } else {
            cursor_p + p_len > work_p_max + FIT_EPSILON
        };
        if band_count > 0 && overflows {
            band_edge += if from_far_secondary {
                -band_max_s
            } else {
                band_max_s
            };
            cursor_p = reset_primary;
            band_max_s = 0.0;
            band_count = 0;
        }
        let raw_p = if reverse_primary {
            cursor_p - p_len
        } else {
            cursor_p
        };
        let raw_s = if from_far_secondary {
            band_edge - s_len
        } else {
            band_edge
        };
        let raw_pos = if horizontal_primary {
            [raw_p, raw_s]
        } else {
            [raw_s, raw_p]
        };
        let clamped = clamp_pos_to_work_area(raw_pos, size, work_area);
        placements.push(DockPlacement {
            id: item.id,
            rect: WindowRect::from_pos_size(clamped, size),
        });
        cursor_p += if reverse_primary { -p_len } else { p_len };
        band_max_s = band_max_s.max(s_len);
        band_count += 1;
    }
    placements
}
