//! 贴边停靠纯逻辑接缝测试（工单 01）：9 态互斥状态机、配置编解码、
//! 单相框工作区 0 像素停靠求解，以及窗口吸附/右键脱离菜单休眠裁决。

use moe_frame::{
    edge_dock::{
        effective_window_snap, snap_detach_menu_visible, solve_multi_frame, solve_single_frame,
        DockFrameInput, DockOrderMode, DockPlacement, EdgeDock, EdgeDockButton, HorizontalDock,
        VerticalDock,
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

fn dock_input(
    id: u64,
    instance_number: u32,
    monitor: WindowRect,
    work_area: WindowRect,
    rect: WindowRect,
) -> DockFrameInput {
    DockFrameInput {
        id,
        instance_number,
        monitor,
        work_area,
        rect,
        sort_rect: rect,
    }
}

#[test]
fn multi_frame_single_vertical_edge_sorts_preserves_free_axis_and_pushes_back_before_wrap() {
    let monitor = WindowRect::from_edges([0.0, 0.0, 1920.0, 1080.0]);
    let work_area = WindowRect::from_edges([0.0, 0.0, 1920.0, 1040.0]);

    // 关闭状态原样返回、空输入返回空。
    assert!(solve_multi_frame(EdgeDock::RIGHT, &[], DockOrderMode::ByPosition).is_empty());
    let f1 = dock_input(
        10,
        2,
        monitor,
        work_area,
        WindowRect::from_pos_size([500.0, 200.0], [300.0, 220.0]),
    );
    let f2 = dock_input(
        20,
        1,
        monitor,
        work_area,
        WindowRect::from_pos_size([700.0, 200.5], [260.0, 280.0]),
    );
    let f3 = dock_input(
        30,
        3,
        monitor,
        work_area,
        WindowRect::from_pos_size([400.0, 450.0], [200.0, 180.0]),
    );

    let off = solve_multi_frame(EdgeDock::OFF, &[f1, f2, f3], DockOrderMode::ByPosition);
    assert_eq!(
        off,
        vec![
            DockPlacement {
                id: f1.id,
                rect: f1.rect
            },
            DockPlacement {
                id: f2.id,
                rect: f2.rect
            },
            DockPlacement {
                id: f3.id,
                rect: f3.rect
            },
        ]
    );

    // 单边靠右：f1(top=200, inst=2) 与 f2(top=200.5, inst=1) 在 1px 容差内按实例编号升序排，
    // 排头起点取排头当前 top=200.5，三扇 0px 紧贴排在右边。
    let right = solve_multi_frame(EdgeDock::RIGHT, &[f1, f2, f3], DockOrderMode::ByPosition);
    assert_eq!(
        right,
        vec![
            DockPlacement {
                id: 20,
                rect: WindowRect::from_pos_size([1660.0, 200.5], [260.0, 280.0]),
            },
            DockPlacement {
                id: 10,
                rect: WindowRect::from_pos_size([1620.0, 480.5], [300.0, 220.0]),
            },
            DockPlacement {
                id: 30,
                rect: WindowRect::from_pos_size([1720.0, 700.5], [200.0, 180.0]),
            },
        ]
    );

    // 自由轴排头靠下但整队总高 (680 <= 1040) 放得下：整体回推到 1040 - 680 = 360，不折列。
    let low_lead = dock_input(
        20,
        1,
        monitor,
        work_area,
        WindowRect::from_pos_size([700.0, 600.0], [260.0, 280.0]),
    );
    let low_mid = dock_input(
        10,
        2,
        monitor,
        work_area,
        WindowRect::from_pos_size([500.0, 700.0], [300.0, 220.0]),
    );
    let low_tail = dock_input(
        30,
        3,
        monitor,
        work_area,
        WindowRect::from_pos_size([400.0, 900.0], [200.0, 180.0]),
    );
    let left_pushback = solve_multi_frame(
        EdgeDock::LEFT,
        &[low_tail, low_lead, low_mid],
        DockOrderMode::ByPosition,
    );
    assert_eq!(
        left_pushback,
        vec![
            DockPlacement {
                id: 20,
                rect: WindowRect::from_pos_size([0.0, 360.0], [260.0, 280.0]),
            },
            DockPlacement {
                id: 10,
                rect: WindowRect::from_pos_size([0.0, 640.0], [300.0, 220.0]),
            },
            DockPlacement {
                id: 30,
                rect: WindowRect::from_pos_size([0.0, 860.0], [200.0, 180.0]),
            },
        ]
    );

    // 总高超出工作区 (1200 > 1040)：退回顶边 0 起排，满列向屏内 0px 折列紧贴前列最宽处。
    let tall_1 = dock_input(
        1,
        1,
        monitor,
        work_area,
        WindowRect::from_pos_size([400.0, 300.0], [200.0, 450.0]),
    );
    let tall_2 = dock_input(
        2,
        2,
        monitor,
        work_area,
        WindowRect::from_pos_size([400.0, 400.0], [340.0, 450.0]),
    );
    let tall_3 = dock_input(
        3,
        3,
        monitor,
        work_area,
        WindowRect::from_pos_size([400.0, 500.0], [180.0, 300.0]),
    );
    let right_wrap = solve_multi_frame(
        EdgeDock::RIGHT,
        &[tall_1, tall_2, tall_3],
        DockOrderMode::ByPosition,
    );
    assert_eq!(
        right_wrap,
        vec![
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([1720.0, 0.0], [200.0, 450.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([1580.0, 450.0], [340.0, 450.0]),
            },
            DockPlacement {
                id: 3,
                rect: WindowRect::from_pos_size([1400.0, 0.0], [180.0, 300.0]),
            },
        ]
    );
}

#[test]
fn multi_frame_single_horizontal_edges_support_free_axis_pushback_and_row_wrap() {
    let monitor = WindowRect::from_edges([0.0, 0.0, 1000.0, 800.0]);
    let work_area = WindowRect::from_edges([0.0, 40.0, 1000.0, 760.0]);

    // 单边靠上：总宽 600 <= 1000，排头 x=550 回推至 1000-600=400，单行 0px 紧贴顶边。
    let a = dock_input(
        1,
        1,
        monitor,
        work_area,
        WindowRect::from_pos_size([550.0, 200.0], [250.0, 180.0]),
    );
    let b = dock_input(
        2,
        2,
        monitor,
        work_area,
        WindowRect::from_pos_size([700.0, 300.0], [350.0, 220.0]),
    );
    assert_eq!(
        solve_multi_frame(EdgeDock::TOP, &[b, a], DockOrderMode::ByPosition),
        vec![
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([400.0, 40.0], [250.0, 180.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([650.0, 40.0], [350.0, 220.0]),
            },
        ]
    );

    // 单边靠下：总宽 1300 > 1000，退回左端 x=0 起排，满行向屏内(-Y)折行紧贴前一行最高处(220)。
    let c = dock_input(
        3,
        3,
        monitor,
        work_area,
        WindowRect::from_pos_size([800.0, 400.0], [700.0, 160.0]),
    );
    let wide_a = dock_input(
        1,
        1,
        monitor,
        work_area,
        WindowRect::from_pos_size([100.0, 200.0], [450.0, 180.0]),
    );
    let wide_b = dock_input(
        2,
        2,
        monitor,
        work_area,
        WindowRect::from_pos_size([300.0, 300.0], [500.0, 220.0]),
    );
    assert_eq!(
        solve_multi_frame(
            EdgeDock::BOTTOM,
            &[wide_a, wide_b, c],
            DockOrderMode::ByPosition
        ),
        vec![
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([0.0, 580.0], [450.0, 180.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([450.0, 540.0], [500.0, 220.0]),
            },
            DockPlacement {
                id: 3,
                rect: WindowRect::from_pos_size([0.0, 380.0], [700.0, 160.0]),
            },
        ]
    );
}

#[test]
fn multi_frame_all_four_corners_pack_vertically_and_wrap_inward_flush_to_widest() {
    let monitor = WindowRect::from_edges([0.0, 0.0, 1000.0, 600.0]);
    let work_area = WindowRect::from_edges([20.0, 30.0, 980.0, 570.0]); // 960 x 540

    let f1 = dock_input(
        1,
        1,
        monitor,
        work_area,
        WindowRect::from_pos_size([300.0, 100.0], [180.0, 250.0]),
    );
    let f2 = dock_input(
        2,
        2,
        monitor,
        work_area,
        WindowRect::from_pos_size([400.0, 250.0], [260.0, 250.0]),
    );
    let f3 = dock_input(
        3,
        3,
        monitor,
        work_area,
        WindowRect::from_pos_size([500.0, 400.0], [150.0, 200.0]),
    );

    // 左上角：从 (20, 30) 往下排 f1, f2（最宽 260），f3 折列至 x=280, y=30。
    assert_eq!(
        solve_multi_frame(EdgeDock::TOP_LEFT, &[f1, f2, f3], DockOrderMode::ByPosition),
        vec![
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([20.0, 30.0], [180.0, 250.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([20.0, 280.0], [260.0, 250.0]),
            },
            DockPlacement {
                id: 3,
                rect: WindowRect::from_pos_size([280.0, 30.0], [150.0, 200.0]),
            },
        ]
    );

    // 右上角：从右缘 980 顶 30 往下排 f1, f2，f3 折列至 right = 980 - 260 = 720。
    assert_eq!(
        solve_multi_frame(
            EdgeDock::TOP_RIGHT,
            &[f1, f2, f3],
            DockOrderMode::ByPosition
        ),
        vec![
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([800.0, 30.0], [180.0, 250.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([720.0, 280.0], [260.0, 250.0]),
            },
            DockPlacement {
                id: 3,
                rect: WindowRect::from_pos_size([570.0, 30.0], [150.0, 200.0]),
            },
        ]
    );

    // 左下角：从底缘 570 往上排（f3 底最靠下先排、f2 次之、f1 折列到 x=20+260=280）。
    assert_eq!(
        solve_multi_frame(
            EdgeDock::BOTTOM_LEFT,
            &[f1, f2, f3],
            DockOrderMode::ByPosition
        ),
        vec![
            DockPlacement {
                id: 3,
                rect: WindowRect::from_pos_size([20.0, 370.0], [150.0, 200.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([20.0, 120.0], [260.0, 250.0]),
            },
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([280.0, 320.0], [180.0, 250.0]),
            },
        ]
    );

    // 右下角：从底缘 570 右缘 980 往上排，折列紧贴前列最宽 260。
    assert_eq!(
        solve_multi_frame(
            EdgeDock::BOTTOM_RIGHT,
            &[f1, f2, f3],
            DockOrderMode::ByPosition
        ),
        vec![
            DockPlacement {
                id: 3,
                rect: WindowRect::from_pos_size([830.0, 370.0], [150.0, 200.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([720.0, 120.0], [260.0, 250.0]),
            },
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([540.0, 320.0], [180.0, 250.0]),
            },
        ]
    );
}

#[test]
fn multi_frame_groups_monitors_independently_and_clamps_extreme_overflow() {
    let mon_a = WindowRect::from_edges([0.0, 0.0, 1920.0, 1080.0]);
    let work_a = WindowRect::from_edges([0.0, 0.0, 1920.0, 1040.0]);
    let mon_b = WindowRect::from_edges([1920.0, 0.0, 3840.0, 1080.0]);
    let work_b = WindowRect::from_edges([1920.0, 48.0, 3840.0, 1080.0]);

    let a1 = dock_input(
        1,
        1,
        mon_a,
        work_a,
        WindowRect::from_pos_size([100.0, 100.0], [300.0, 300.0]),
    );
    let b1 = dock_input(
        2,
        2,
        mon_b,
        work_b,
        WindowRect::from_pos_size([2100.0, 200.0], [400.0, 250.0]),
    );
    let a2 = dock_input(
        3,
        3,
        mon_a,
        work_a,
        WindowRect::from_pos_size([200.0, 450.0], [250.0, 200.0]),
    );

    let multi = solve_multi_frame(EdgeDock::TOP_LEFT, &[a1, b1, a2], DockOrderMode::ByPosition);
    assert_eq!(
        multi,
        vec![
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([0.0, 0.0], [300.0, 300.0]),
            },
            DockPlacement {
                id: 3,
                rect: WindowRect::from_pos_size([0.0, 300.0], [250.0, 200.0]),
            },
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([1920.0, 48.0], [400.0, 250.0]),
            },
        ]
    );

    // 极端多列折出工作区对侧边界：全部钳制进工作区，且不缩小任何相框尺寸。
    let tiny_mon = WindowRect::from_edges([0.0, 0.0, 500.0, 400.0]);
    let tiny_work = WindowRect::from_edges([0.0, 0.0, 500.0, 400.0]);
    let wide_1 = dock_input(
        11,
        1,
        tiny_mon,
        tiny_work,
        WindowRect::from_pos_size([0.0, 0.0], [300.0, 300.0]),
    );
    let wide_2 = dock_input(
        12,
        2,
        tiny_mon,
        tiny_work,
        WindowRect::from_pos_size([0.0, 300.0], [300.0, 300.0]),
    );
    let wide_3 = dock_input(
        13,
        3,
        tiny_mon,
        tiny_work,
        WindowRect::from_pos_size([300.0, 0.0], [300.0, 300.0]),
    );
    let clamped = solve_multi_frame(
        EdgeDock::TOP_RIGHT,
        &[wide_1, wide_2, wide_3],
        DockOrderMode::ByPosition,
    );
    for placement in &clamped {
        assert!(placement.rect.left >= tiny_work.left);
        assert!(placement.rect.top >= tiny_work.top);
        assert!(placement.rect.right <= tiny_work.right);
        assert!(placement.rect.bottom <= tiny_work.bottom);
        assert_eq!(
            [placement.rect.width(), placement.rect.height()],
            [300.0, 300.0]
        );
    }
    assert_eq!(clamped[0].rect.left, 200.0);
    assert_eq!(clamped[1].rect.left, 0.0);
    assert_eq!(clamped[2].rect.left, 0.0);
}

#[test]
fn multi_frame_preserve_order_uses_pre_resize_sort_rect_and_keeps_wrapped_columns() {
    let monitor = WindowRect::from_edges([0.0, 0.0, 1000.0, 600.0]);
    let work_area = WindowRect::from_edges([0.0, 0.0, 1000.0, 600.0]);

    // 1) 右下角（自下而上）：原本 B 在底端 (bottom=600)、A 在上方 (bottom=350)。
    //    A 变高时若误用变高后矩形，其底边会超过 B；用变尺寸前 sort_rect 保持 B→A 次序。
    let pre_b = WindowRect::from_pos_size([700.0, 350.0], [300.0, 250.0]);
    let pre_a = WindowRect::from_pos_size([700.0, 100.0], [300.0, 250.0]);
    let post_a = WindowRect::from_pos_size([700.0, 100.0], [300.0, 520.0]);
    let frame_a = DockFrameInput {
        id: 1,
        instance_number: 1,
        monitor,
        work_area,
        rect: post_a,
        sort_rect: pre_a,
    };
    let frame_b = DockFrameInput {
        id: 2,
        instance_number: 2,
        monitor,
        work_area,
        rect: pre_b,
        sort_rect: pre_b,
    };
    let bottom_right = solve_multi_frame(
        EdgeDock::BOTTOM_RIGHT,
        &[frame_a, frame_b],
        DockOrderMode::PreserveOrder,
    );
    assert_eq!(
        bottom_right,
        vec![
            DockPlacement {
                id: 2,
                rect: WindowRect::from_pos_size([700.0, 350.0], [300.0, 250.0]),
            },
            DockPlacement {
                id: 1,
                rect: WindowRect::from_pos_size([400.0, 80.0], [300.0, 520.0]),
            },
        ]
    );

    // 2) 已折列保序：Col 0 为 [c0_a, c0_b]，Col 1 为 [c1_c (top=0, inst=1)]。
    //    即使 c1_c 的 top=0 且实例编号最小，Col 0 缩小后仍留在 Col 0 之后（不得跳入 Col 0 排在 c0_b 前）。
    let c0_a = DockFrameInput {
        id: 10,
        instance_number: 2,
        monitor,
        work_area,
        rect: WindowRect::from_pos_size([0.0, 0.0], [250.0, 150.0]),
        sort_rect: WindowRect::from_pos_size([0.0, 0.0], [250.0, 300.0]),
    };
    let c0_b = dock_input(
        20,
        3,
        monitor,
        work_area,
        WindowRect::from_pos_size([0.0, 300.0], [250.0, 300.0]),
    );
    let c1_c = dock_input(
        30,
        1,
        monitor,
        work_area,
        WindowRect::from_pos_size([250.0, 0.0], [200.0, 120.0]),
    );
    let preserved = solve_multi_frame(
        EdgeDock::TOP_LEFT,
        &[c1_c, c0_b, c0_a],
        DockOrderMode::PreserveOrder,
    );
    assert_eq!(
        preserved,
        vec![
            DockPlacement {
                id: 10,
                rect: WindowRect::from_pos_size([0.0, 0.0], [250.0, 150.0]),
            },
            DockPlacement {
                id: 20,
                rect: WindowRect::from_pos_size([0.0, 150.0], [250.0, 300.0]),
            },
            DockPlacement {
                id: 30,
                rect: WindowRect::from_pos_size([0.0, 450.0], [200.0, 120.0]),
            },
        ]
    );
}
