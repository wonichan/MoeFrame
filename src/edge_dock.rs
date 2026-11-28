//! 贴边停靠纯逻辑模块（贴边停靠专题工单 01）：9 态停靠模式、
//! 设置窗 5 按钮点选转换状态机、配置编解码、窗口吸附休眠裁决
//! 与物理像素停靠求解。
//!
//! 本模块不依赖任何 GUI 或 Win32 系统调用，全部规则以纯函数表达。

use crate::snap::WindowRect;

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

/// 将给定尺寸与目标左上角钳制进工作区边界内（0 像素边界；窗口大于
/// 工作区时退守工作区起始边，防飞出屏幕外）。供单窗与后续多窗求解共用。
pub fn clamp_pos_to_work_area(pos: [f32; 2], size: [f32; 2], work_area: WindowRect) -> [f32; 2] {
    let max_x = (work_area.right - size[0]).max(work_area.left);
    let max_y = (work_area.bottom - size[1]).max(work_area.top);
    [
        pos[0].clamp(work_area.left, max_x),
        pos[1].clamp(work_area.top, max_y),
    ]
}

/// 单相框物理像素贴边停靠求解：
/// - 关闭状态原样返回 `frame`；
/// - 选中边 0 像素紧贴对应工作区边缘；
/// - 单边停靠保留正交自由轴位置（越界时最小回推至工作区边界）；
/// - 四角落严格钉在对应角落（超出工作区时钳制到工作区起始边）。
pub fn solve_single_frame(dock: EdgeDock, frame: WindowRect, work_area: WindowRect) -> WindowRect {
    if !dock.is_active() {
        return frame;
    }
    let size = [frame.width(), frame.height()];
    let raw_x = match dock.horizontal {
        HorizontalDock::None => frame.left,
        HorizontalDock::Left => work_area.left,
        HorizontalDock::Right => work_area.right - size[0],
    };
    let raw_y = match dock.vertical {
        VerticalDock::None => frame.top,
        VerticalDock::Top => work_area.top,
        VerticalDock::Bottom => work_area.bottom - size[1],
    };
    let clamped = clamp_pos_to_work_area([raw_x, raw_y], size, work_area);
    WindowRect::from_pos_size(clamped, size)
}
