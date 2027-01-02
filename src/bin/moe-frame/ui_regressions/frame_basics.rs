use super::harness::*;
use eframe::egui::{self, Context, Event, Modifiers, PointerButton, Pos2};

#[test]
fn the_frame_context_menu_opens_on_secondary_click() {
    let ctx = Context::default();
    let pos = Pos2::new(100.0, 100.0);
    frame(&ctx, vec![Event::PointerMoved(pos)]);
    frame(
        &ctx,
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(frame(
        &ctx,
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    ));
}
#[test]
fn tray_left_click_toggles_visibility_and_right_click_is_reserved_for_menu() {
    use crate::tray_click_intent;

    assert!(matches!(
        tray_click_intent(
            tray_icon::MouseButton::Left,
            tray_icon::MouseButtonState::Up,
            true
        ),
        Some(crate::Intent::ToggleVisibilityRequested { focused: true })
    ));
    assert!(tray_click_intent(
        tray_icon::MouseButton::Left,
        tray_icon::MouseButtonState::Down,
        false
    )
    .is_none());
    assert!(tray_click_intent(
        tray_icon::MouseButton::Right,
        tray_icon::MouseButtonState::Up,
        false
    )
    .is_none());
}

#[test]
fn real_frame_menu_controls_session_window_level_without_changing_playback_or_visibility() {
    let (mut app, temp) = test_app("window-layer-menu");
    let ctx = Context::default();
    let current = temp.join("images/current.png");
    let other = temp.join("images/other.png");

    app.core.handle(moe_frame::app_core::Intent::FolderPicked(
        temp.join("images"),
    ));
    app.core
        .handle(moe_frame::app_core::Intent::ScanCompleted(vec![
            current.clone(),
            other,
        ]));
    app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(current.clone()),
        now_ms: 100,
    });
    let seq = app
        .pipeline
        .begin_load(moe_frame::loading::DisplayMode::Fit, [400, 300]);
    assert_eq!(
        app.pipeline.nav_reply(seq, Some(&current)),
        moe_frame::display_data::NavDecision::Accept
    );
    app.pipeline.promote_incoming();

    let before_view = app.core.view();
    let before_deadline = app.core.next_deadline_ms();
    let before_playing = app.core.is_playing();
    let before_visible = app.core.frame_visible();
    assert_eq!(
        before_view,
        moe_frame::app_core::View::Showing(current.clone())
    );
    assert!(before_deadline.is_some(), "seeded playback has a deadline");
    assert_eq!(
        app.pipeline.current_key().map(|key| &key.path),
        Some(&current)
    );

    let opened = open_context_menu(&mut app, &ctx);
    assert!(painted_text_center(&opened, "置于顶层").is_some());
    assert!(painted_text_center(&opened, "置于底层").is_some());
    assert!(painted_text_center(&opened, "普通层级").is_none());
    let top = choose_menu_item(&mut app, &ctx, "置于顶层");
    assert!(has_window_level_command(
        &top,
        egui::WindowLevel::AlwaysOnTop
    ));
    assert!(!has_geometry_command(&top));

    let opened = open_context_menu(&mut app, &ctx);
    assert!(painted_text_center(&opened, "✓ 置于顶层").is_some());
    assert!(painted_text_center(&opened, "置于顶层").is_none());
    assert!(painted_text_center(&opened, "置于底层").is_some());
    assert!(painted_text_center(&opened, "✓ 置于底层").is_none());
    let bottom = choose_menu_item(&mut app, &ctx, "置于底层");
    assert!(has_window_level_command(
        &bottom,
        egui::WindowLevel::AlwaysOnBottom
    ));
    assert!(!has_geometry_command(&bottom));

    let opened = open_context_menu(&mut app, &ctx);
    assert!(painted_text_center(&opened, "置于顶层").is_some());
    assert!(painted_text_center(&opened, "✓ 置于顶层").is_none());
    assert!(painted_text_center(&opened, "置于底层").is_none());
    assert!(painted_text_center(&opened, "✓ 置于底层").is_some());
    let normal = choose_menu_item(&mut app, &ctx, "✓ 置于底层");
    assert!(has_window_level_command(&normal, egui::WindowLevel::Normal));
    assert!(!has_geometry_command(&normal));

    let opened = open_context_menu(&mut app, &ctx);
    assert!(painted_text_center(&opened, "置于顶层").is_some());
    assert!(painted_text_center(&opened, "置于底层").is_some());
    assert!(painted_text_center(&opened, "✓ 置于顶层").is_none());
    assert!(painted_text_center(&opened, "✓ 置于底层").is_none());
    let top = choose_menu_item(&mut app, &ctx, "置于顶层");
    assert!(has_window_level_command(
        &top,
        egui::WindowLevel::AlwaysOnTop
    ));
    assert!(!has_geometry_command(&top));

    let opened = open_context_menu(&mut app, &ctx);
    assert!(painted_text_center(&opened, "✓ 置于顶层").is_some());
    assert!(painted_text_center(&opened, "置于顶层").is_none());
    let normal = choose_menu_item(&mut app, &ctx, "✓ 置于顶层");
    assert!(has_window_level_command(&normal, egui::WindowLevel::Normal));
    assert!(!has_geometry_command(&normal));

    open_context_menu(&mut app, &ctx);
    let bottom = choose_menu_item(&mut app, &ctx, "置于底层");
    assert!(has_window_level_command(
        &bottom,
        egui::WindowLevel::AlwaysOnBottom
    ));
    assert!(!has_geometry_command(&bottom));
    let opened = open_context_menu(&mut app, &ctx);
    assert!(painted_text_center(&opened, "✓ 置于底层").is_some());
    assert!(painted_text_center(&opened, "置于底层").is_none());

    let top = choose_menu_item(&mut app, &ctx, "置于顶层");
    assert!(has_window_level_command(
        &top,
        egui::WindowLevel::AlwaysOnTop
    ));
    assert!(!has_geometry_command(&top));
    let opened = open_context_menu(&mut app, &ctx);
    assert!(painted_text_center(&opened, "✓ 置于顶层").is_some());
    assert!(painted_text_center(&opened, "置于顶层").is_none());
    let normal = choose_menu_item(&mut app, &ctx, "✓ 置于顶层");
    assert!(has_window_level_command(&normal, egui::WindowLevel::Normal));
    assert!(!has_geometry_command(&normal));

    assert_eq!(app.core.view(), before_view);
    assert_eq!(app.core.next_deadline_ms(), before_deadline);
    assert_eq!(
        app.pipeline.current_key().map(|key| &key.path),
        Some(&current)
    );
    assert_eq!(app.core.is_playing(), before_playing);
    assert_eq!(app.core.frame_visible(), before_visible);
    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn window_level_is_reasserted_on_focus_loss_for_non_normal_levels_only() {
    // 置顶守擂（置顶守擂工单 01）：菜单设层级的发送点由既有测试钉
    // 住；本测试钉守擂——非 Normal 层级在失焦边沿重申、节流压住的
    // 重申到期补发、Normal 零重申。焦点与时刻经 RawInput 注入。
    let (mut app, temp) = test_app("window-level-guard");
    let ctx = Context::default();
    let current = temp.join("images/current.png");
    let other = temp.join("images/other.png");
    app.core.handle(moe_frame::app_core::Intent::FolderPicked(
        temp.join("images"),
    ));
    app.core
        .handle(moe_frame::app_core::Intent::ScanCompleted(vec![
            current.clone(),
            other,
        ]));
    app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(current.clone()),
        now_ms: 100,
    });
    let seq = app
        .pipeline
        .begin_load(moe_frame::loading::DisplayMode::Fit, [400, 300]);
    assert_eq!(
        app.pipeline.nav_reply(seq, Some(&current)),
        moe_frame::display_data::NavDecision::Accept
    );
    app.pipeline.promote_incoming();

    open_context_menu(&mut app, &ctx);
    let top = choose_menu_item(&mut app, &ctx, "置于顶层");
    assert!(has_window_level_command(
        &top,
        egui::WindowLevel::AlwaysOnTop
    ));

    // 聚焦帧无重申；失焦边沿帧重申一次；持续失焦不重复发。
    let focused = run_focus_frame(&mut app, &ctx, true, 10.0);
    assert!(!has_window_level_command(
        &focused,
        egui::WindowLevel::AlwaysOnTop
    ));
    let lost = run_focus_frame(&mut app, &ctx, false, 10.1);
    assert!(has_window_level_command(
        &lost,
        egui::WindowLevel::AlwaysOnTop
    ));
    let still = run_focus_frame(&mut app, &ctx, false, 10.2);
    assert!(!has_window_level_command(
        &still,
        egui::WindowLevel::AlwaysOnTop
    ));
    // 间隔内再次失焦：本帧被节流压住；间隔到期后在失焦帧补发。
    run_focus_frame(&mut app, &ctx, true, 10.3);
    let throttled = run_focus_frame(&mut app, &ctx, false, 10.4);
    assert!(!has_window_level_command(
        &throttled,
        egui::WindowLevel::AlwaysOnTop
    ));
    let deferred = run_focus_frame(&mut app, &ctx, false, 11.2);
    assert!(has_window_level_command(
        &deferred,
        egui::WindowLevel::AlwaysOnTop
    ));

    // 置于底层同理：失焦边沿重申 AlwaysOnBottom。
    open_context_menu(&mut app, &ctx);
    let bottom = choose_menu_item(&mut app, &ctx, "置于底层");
    assert!(has_window_level_command(
        &bottom,
        egui::WindowLevel::AlwaysOnBottom
    ));
    run_focus_frame(&mut app, &ctx, true, 20.0);
    let lost = run_focus_frame(&mut app, &ctx, false, 20.1);
    assert!(has_window_level_command(
        &lost,
        egui::WindowLevel::AlwaysOnBottom
    ));

    // Normal 零重申：切回普通层级后，失焦边沿不产生任何层级命令。
    open_context_menu(&mut app, &ctx);
    let normal = choose_menu_item(&mut app, &ctx, "✓ 置于底层");
    assert!(has_window_level_command(&normal, egui::WindowLevel::Normal));
    run_focus_frame(&mut app, &ctx, true, 30.0);
    let lost = run_focus_frame(&mut app, &ctx, false, 30.1);
    for level in [
        egui::WindowLevel::AlwaysOnTop,
        egui::WindowLevel::AlwaysOnBottom,
        egui::WindowLevel::Normal,
    ] {
        assert!(!has_window_level_command(&lost, level));
    }
    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn the_frame_clear_color_is_fully_transparent() {
    // 窗口投影工单 04：清屏色恒为全透明——自由函数本身与 FrameApp
    // 的 trait 覆盖两头都钉死，防 eframe 默认深灰清屏层回归。
    assert_eq!(crate::frame_ui::transparent_clear_color(), [0.0; 4]);
    let (app, temp) = test_app("clear-color");
    let via_trait = <crate::FrameApp as eframe::App>::clear_color(&app, &egui::Visuals::default());
    assert_eq!(via_trait, [0.0; 4]);
    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn context_menu_hides_image_actions_when_empty_and_shows_formatted_move_submenu_when_showing() {
    // 无图空状态：右键菜单隐藏「移动图片」和「删除图片」，保留常规项。
    let (mut empty_app, empty_temp) = test_app("image-actions-empty");
    let empty_ctx = Context::default();
    let empty_menu = open_context_menu(&mut empty_app, &empty_ctx);
    assert!(painted_text_center(&empty_menu, "移动图片").is_none());
    assert!(painted_text_center(&empty_menu, "删除图片").is_none());
    assert!(painted_text_center(&empty_menu, "设置").is_some());
    assert!(painted_text_center(&empty_menu, "退出").is_some());
    let _ = std::fs::remove_dir_all(empty_temp);

    // 有图显示状态：右键菜单出现「移动图片」和「删除图片」，展开子菜单显示
    // 自定义别名、无别名目录名、重名附父目录消歧及底部固定「选择其他目录…」。
    let (mut app, temp) = test_app("image-actions-showing");
    let ctx = Context::default();
    let current = temp.join("images/current.png");
    let other = temp.join("images/other.png");
    app.core.handle(moe_frame::app_core::Intent::FolderPicked(
        temp.join("images"),
    ));
    app.core
        .handle(moe_frame::app_core::Intent::ScanCompleted(vec![
            current.clone(),
            other,
        ]));
    app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(current),
        now_ms: 0,
    });
    app.move_targets = vec![
        moe_frame::config::MoveTarget {
            path: r"D:\Pics\Anime".to_owned(),
            alias: Some("二次元精选".to_owned()),
        },
        moe_frame::config::MoveTarget {
            path: r"E:\Wallpapers".to_owned(),
            alias: None,
        },
        moe_frame::config::MoveTarget {
            path: r"D:\Work\Fav".to_owned(),
            alias: None,
        },
        moe_frame::config::MoveTarget {
            path: r"E:\Personal\Fav".to_owned(),
            alias: None,
        },
    ];

    let opened = open_context_menu(&mut app, &ctx);
    let move_pos = painted_text_center(&opened, "移动图片")
        .expect("showing frame context menu must display 移动图片");
    assert!(
        painted_text_center(&opened, "删除图片").is_some(),
        "showing frame context menu must display 删除图片"
    );

    // 悬停并推进时间展开「移动图片」子菜单，校验全部条目与消歧文案。
    run_app_frame_at(&mut app, &ctx, 1.0, vec![Event::PointerMoved(move_pos)]);
    run_app_frame_at(&mut app, &ctx, 1.5, vec![Event::PointerMoved(move_pos)]);
    let submenu = run_app_frame_at(&mut app, &ctx, 2.0, Vec::new());
    assert!(painted_text_center(&submenu, "二次元精选").is_some());
    assert!(painted_text_center(&submenu, "Wallpapers").is_some());
    assert!(painted_text_center(&submenu, "Work / Fav").is_some());
    assert!(painted_text_center(&submenu, "Personal / Fav").is_some());
    assert!(painted_text_center(&submenu, "选择其他目录…").is_some());
    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn toast_is_painted_within_lifetime_and_cleared_after_expiry() {
    for (tag, appearance) in [
        ("toast-builtin", moe_frame::config::AppearanceMode::Builtin),
        ("toast-minimal", moe_frame::config::AppearanceMode::Minimal),
    ] {
        let (mut app, temp) = test_app(tag);
        let ctx = Context::default();
        app.appearance = appearance;
        app.show_toast("已移入回收站", 10_000);

        let visible = run_app_frame_at(&mut app, &ctx, 10.5, Vec::new());
        assert!(
            painted_text_center(&visible, "已移入回收站").is_some(),
            "{tag}: toast should be painted while active"
        );
        assert!(app.toast.is_some());

        let still_visible = run_app_frame_at(&mut app, &ctx, 11.4, Vec::new());
        assert!(
            painted_text_center(&still_visible, "已移入回收站").is_some(),
            "{tag}: toast should stay painted just before 1.5s expiry"
        );

        let expired = run_app_frame_at(&mut app, &ctx, 11.5, Vec::new());
        assert!(
            painted_text_center(&expired, "已移入回收站").is_none(),
            "{tag}: toast must disappear once 1.5s deadline is reached"
        );
        assert!(app.toast.is_none());
        let _ = std::fs::remove_dir_all(temp);
    }
}

#[test]
fn apply_image_removed_clears_state_when_last_image_is_removed() {
    let (mut app, temp) = test_app("image-removed-last");
    let ctx = Context::default();
    let only = temp.join("images/only.png");
    app.core.handle(moe_frame::app_core::Intent::FolderPicked(
        temp.join("images"),
    ));
    app.core
        .handle(moe_frame::app_core::Intent::ScanCompleted(vec![
            only.clone()
        ]));
    app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(only.clone()),
        now_ms: 0,
    });
    let seq = app
        .pipeline
        .begin_load(moe_frame::loading::DisplayMode::Fit, [400, 300]);
    assert_eq!(
        app.pipeline.nav_reply(seq, Some(&only)),
        moe_frame::display_data::NavDecision::Accept
    );
    app.pipeline.promote_incoming();

    app.apply_image_removed(&ctx, only);
    assert_eq!(app.core.view(), moe_frame::app_core::View::Empty);
    assert!(app.texture.is_none());
    assert!(app.incoming.is_none());
    assert!(app.transition.is_none());
    assert!(app.held_autoplay.is_none());
    assert!(app.pipeline.current_key().is_none());
    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn settings_move_target_rows_place_path_above_its_own_delete_button_and_delete_works() {
    let (mut app, temp) = test_app("move-target-row-order-and-delete");
    let ctx = Context::default();
    let config_path = temp.join("config.toml");

    let first_path = r"E:\picture\first_dir".to_owned();
    let missing_path = r"E:\picture\missing_renamed_dir".to_owned();
    app.move_targets = vec![
        moe_frame::config::MoveTarget {
            path: first_path.clone(),
            alias: None,
        },
        moe_frame::config::MoveTarget {
            path: missing_path.clone(),
            alias: None,
        },
    ];
    app.sync.save_move_targets(&app.move_targets);

    app.request_settings(&ctx);
    assert!(app.settings_open);

    let output = run_settings_frame(&mut app, &ctx, Vec::new());
    let first_path_pos =
        painted_text_center(&output, &first_path).expect("first move target path must be painted");
    let missing_path_pos = painted_text_center(&output, &missing_path)
        .expect("second move target path must be painted");

    let mut delete_positions: Vec<Pos2> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(shape) if shape.galley.text() == "删除" => {
                Some(shape.pos + shape.galley.size() * 0.5)
            }
            _ => None,
        })
        .collect();
    delete_positions.sort_by(|a, b| a.y.total_cmp(&b.y));
    assert_eq!(
        delete_positions.len(),
        2,
        "each move target row must paint its own 删除 button"
    );

    // 每条常用移动目录必须先显示路径、再紧跟该条目的编辑与「删除」按钮，
    // 防止路径贴在上一条按钮下方而让人误把下一条按钮当成本条按钮、末条显得「没有删除按钮」。
    assert!(
        first_path_pos.y < delete_positions[0].y,
        "first path (y={}) must appear above its own 删除 button (y={})",
        first_path_pos.y,
        delete_positions[0].y
    );
    assert!(
        delete_positions[0].y < missing_path_pos.y,
        "first 删除 button (y={}) must appear above second path (y={})",
        delete_positions[0].y,
        missing_path_pos.y
    );
    assert!(
        missing_path_pos.y < delete_positions[1].y,
        "second path (y={}) must appear above its own 删除 button (y={})",
        missing_path_pos.y,
        delete_positions[1].y
    );

    // 点击第二条（已改名/不存在目录）路径正下方的「删除」按钮：立即从内存与磁盘移除该条。
    let del_pos = delete_positions[1];
    run_settings_frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(del_pos),
            pointer_button(del_pos, PointerButton::Primary, true),
        ],
    );
    run_settings_frame(
        &mut app,
        &ctx,
        vec![pointer_button(del_pos, PointerButton::Primary, false)],
    );
    let after = run_settings_frame(&mut app, &ctx, Vec::new());

    assert_eq!(app.move_targets.len(), 1);
    assert_eq!(app.move_targets[0].path, first_path);
    assert!(painted_text_center(&after, &missing_path).is_none());
    let disk = std::fs::read_to_string(&config_path).unwrap();
    assert!(!disk.contains("missing_renamed_dir"), "{disk}");
    assert!(disk.contains("first_dir"), "{disk}");

    let _ = std::fs::remove_dir_all(temp);
}
