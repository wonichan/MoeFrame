//! 贴边停靠纯逻辑接缝测试（工单 01）：9 态互斥状态机、配置编解码、
//! 单相框工作区 0 像素停靠求解，以及窗口吸附/右键脱离菜单休眠裁决。

use moe_frame::{
    edge_dock::{
        effective_window_snap, snap_detach_menu_visible, solve_single_frame, EdgeDock,
        EdgeDockButton, HorizontalDock, VerticalDock,
    },
    snap::WindowRect,
};

#[test]
fn edge_dock_defaults_to_off_and_toggles_through_all_nine_states() {
    let mut dock = EdgeDock::default();
    assert_eq!(dock, EdgeDock::OFF);
    assert!(!dock.is_active());
    assert!(dock.is_button_selected(EdgeDockButton::Off));
    for dir in [
        EdgeDockButton::Left,
        EdgeDockButton::Right,
        EdgeDockButton::Top,
        EdgeDockButton::Bottom,
    ] {
        assert!(!dock.is_button_selected(dir));
    }

    // 点「关闭」保持关闭；单选各方向后再点自身取消回关闭。
    assert_eq!(dock.toggle(EdgeDockButton::Off), EdgeDock::OFF);

    dock = dock.toggle(EdgeDockButton::Left);
    assert_eq!(dock, EdgeDock::LEFT);
    assert!(dock.is_active());
    assert!(dock.is_button_selected(EdgeDockButton::Left));
    assert!(!dock.is_button_selected(EdgeDockButton::Off));
    assert_eq!(dock.toggle(EdgeDockButton::Left), EdgeDock::OFF);

    // 对立方向互斥覆盖；跨轴自由组合成四角落。
    dock = EdgeDock::LEFT.toggle(EdgeDockButton::Right);
    assert_eq!(dock, EdgeDock::RIGHT);

    dock = dock.toggle(EdgeDockButton::Top);
    assert_eq!(dock, EdgeDock::TOP_RIGHT);
    assert!(dock.is_button_selected(EdgeDockButton::Right));
    assert!(dock.is_button_selected(EdgeDockButton::Top));
    assert!(!dock.is_button_selected(EdgeDockButton::Left));
    assert!(!dock.is_button_selected(EdgeDockButton::Bottom));

    // 角落状态点击对立方向，仅替换该轴、保留正交轴。
    dock = dock.toggle(EdgeDockButton::Left);
    assert_eq!(dock, EdgeDock::TOP_LEFT);

    dock = dock.toggle(EdgeDockButton::Bottom);
    assert_eq!(dock, EdgeDock::BOTTOM_LEFT);

    dock = dock.toggle(EdgeDockButton::Right);
    assert_eq!(dock, EdgeDock::BOTTOM_RIGHT);

    // 角落状态再次点击已选方向，仅取消该轴、退回单边；再取消另轴回关闭。
    dock = dock.toggle(EdgeDockButton::Right);
    assert_eq!(dock, EdgeDock::BOTTOM);
    dock = dock.toggle(EdgeDockButton::Bottom);
    assert_eq!(dock, EdgeDock::OFF);

    // 任意角落点击「关闭」直接归零。
    assert_eq!(
        EdgeDock::new(HorizontalDock::Left, VerticalDock::Top).toggle(EdgeDockButton::Off),
        EdgeDock::OFF
    );
}

#[test]
fn edge_dock_config_strings_round_trip_all_nine_states_and_reject_invalid() {
    let cases = [
        (EdgeDock::OFF, "off"),
        (EdgeDock::LEFT, "left"),
        (EdgeDock::RIGHT, "right"),
        (EdgeDock::TOP, "top"),
        (EdgeDock::BOTTOM, "bottom"),
        (EdgeDock::TOP_LEFT, "top_left"),
        (EdgeDock::TOP_RIGHT, "top_right"),
        (EdgeDock::BOTTOM_LEFT, "bottom_left"),
        (EdgeDock::BOTTOM_RIGHT, "bottom_right"),
    ];
    for (dock, expected) in cases {
        assert_eq!(dock.as_str(), expected);
        assert_eq!(EdgeDock::from_config_str(expected), Some(dock));
    }

    for invalid in [
        "", "none", "center", "LEFT", "top-left", "left_top", "bogus",
    ] {
        assert_eq!(EdgeDock::from_config_str(invalid), None, "{invalid}");
    }
}

#[test]
fn active_edge_dock_puts_window_snap_and_detach_menu_to_sleep() {
    assert!(effective_window_snap(true, EdgeDock::OFF));
    assert!(!effective_window_snap(false, EdgeDock::OFF));
    assert!(snap_detach_menu_visible(true, EdgeDock::OFF));
    assert!(!snap_detach_menu_visible(false, EdgeDock::OFF));

    for active in [
        EdgeDock::LEFT,
        EdgeDock::RIGHT,
        EdgeDock::TOP,
        EdgeDock::BOTTOM,
        EdgeDock::TOP_LEFT,
        EdgeDock::TOP_RIGHT,
        EdgeDock::BOTTOM_LEFT,
        EdgeDock::BOTTOM_RIGHT,
    ] {
        assert!(!effective_window_snap(true, active), "{active:?}");
        assert!(!effective_window_snap(false, active), "{active:?}");
        assert!(!snap_detach_menu_visible(true, active), "{active:?}");
        assert!(!snap_detach_menu_visible(false, active), "{active:?}");
    }
}

#[test]
fn single_frame_solver_docks_edges_corners_free_axis_and_oversized_frames() {
    let work_area = WindowRect::from_edges([1920.0, 48.0, 3840.0, 1040.0]);
    let frame = WindowRect::from_pos_size([2300.0, 300.0], [400.0, 300.0]);

    // 关闭状态原样不动。
    let off_frame = WindowRect::from_pos_size([500.0, 20.0], [400.0, 300.0]);
    assert_eq!(
        solve_single_frame(EdgeDock::OFF, off_frame, work_area),
        off_frame
    );

    // 单边左/右：0px 贴紧工作区，保留自由纵轴位置。
    assert_eq!(
        solve_single_frame(EdgeDock::LEFT, frame, work_area),
        WindowRect::from_pos_size([1920.0, 300.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(EdgeDock::RIGHT, frame, work_area),
        WindowRect::from_pos_size([3440.0, 300.0], [400.0, 300.0])
    );

    // 单边右，自由纵轴越上/下界时最小回推到工作区边缘。
    assert_eq!(
        solve_single_frame(
            EdgeDock::RIGHT,
            WindowRect::from_pos_size([2300.0, 10.0], [400.0, 300.0]),
            work_area
        ),
        WindowRect::from_pos_size([3440.0, 48.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(
            EdgeDock::RIGHT,
            WindowRect::from_pos_size([2300.0, 900.0], [400.0, 300.0]),
            work_area
        ),
        WindowRect::from_pos_size([3440.0, 740.0], [400.0, 300.0])
    );

    // 单边上/下：0px 贴紧工作区，保留自由横轴位置；越左/右界最小回推。
    assert_eq!(
        solve_single_frame(EdgeDock::TOP, frame, work_area),
        WindowRect::from_pos_size([2300.0, 48.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(EdgeDock::BOTTOM, frame, work_area),
        WindowRect::from_pos_size([2300.0, 740.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(
            EdgeDock::BOTTOM,
            WindowRect::from_pos_size([1800.0, 500.0], [400.0, 300.0]),
            work_area
        ),
        WindowRect::from_pos_size([1920.0, 740.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(
            EdgeDock::BOTTOM,
            WindowRect::from_pos_size([3600.0, 500.0], [400.0, 300.0]),
            work_area
        ),
        WindowRect::from_pos_size([3440.0, 740.0], [400.0, 300.0])
    );

    // 四角落：严格钉在工作区四角 0px。
    assert_eq!(
        solve_single_frame(EdgeDock::TOP_LEFT, frame, work_area),
        WindowRect::from_pos_size([1920.0, 48.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(EdgeDock::TOP_RIGHT, frame, work_area),
        WindowRect::from_pos_size([3440.0, 48.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(EdgeDock::BOTTOM_LEFT, frame, work_area),
        WindowRect::from_pos_size([1920.0, 740.0], [400.0, 300.0])
    );
    assert_eq!(
        solve_single_frame(EdgeDock::BOTTOM_RIGHT, frame, work_area),
        WindowRect::from_pos_size([3440.0, 740.0], [400.0, 300.0])
    );

    // 超出工作区尺寸时，钳制到工作区起始边且保持原尺寸不变。
    let huge = WindowRect::from_pos_size([2500.0, 500.0], [2200.0, 1200.0]);
    assert_eq!(
        solve_single_frame(EdgeDock::BOTTOM_RIGHT, huge, work_area),
        WindowRect::from_pos_size([1920.0, 48.0], [2200.0, 1200.0])
    );
}
