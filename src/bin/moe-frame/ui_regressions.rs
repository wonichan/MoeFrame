//! 宿主输入回归测试。

use eframe::egui::{
    self, CentralPanel, Color32, Context, Event, Frame, Modifiers, PointerButton, Pos2, RawInput,
    Rect, Vec2,
};

fn frame(ctx: &Context, events: Vec<Event>) -> bool {
    let mut opened = false;
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 200.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let panel = CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ui, |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), egui::CornerRadius::ZERO, Color32::BLACK);
            });
        panel
            .response
            .interact(egui::Sense::click())
            .context_menu(|ui| {
                ui.label("frame menu");
            });
        opened = panel.response.context_menu_opened();
    });
    output.textures_delta.clear();
    opened
}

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
    use super::tray_click_intent;

    assert!(matches!(
        tray_click_intent(
            tray_icon::MouseButton::Left,
            tray_icon::MouseButtonState::Up,
            true
        ),
        Some(super::Intent::ToggleVisibilityRequested { focused: true })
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

fn test_app(test_id: &str) -> (super::FrameApp, std::path::PathBuf) {
    use std::sync::mpsc::channel;

    struct NoAutostart;
    impl moe_frame::autostart::AutostartStore for NoAutostart {
        fn read_enabled(&mut self) -> std::io::Result<bool> {
            Ok(false)
        }
        fn set_enabled(&mut self, _enabled: bool, _command: &str) -> std::io::Result<()> {
            Ok(())
        }
    }

    assert!(
        !test_id.is_empty()
            && test_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
        "test ID must be a filename-safe ASCII slug"
    );
    let temp = std::env::temp_dir().join(format!(
        "moe-frame-ui-regression-{}-{test_id}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp).expect("test temp directory can be created");
    let config_path = temp.join("config.toml");
    let log_path = temp.join("test.log");
    let (sync, package) =
        moe_frame::config_sync::ConfigSync::startup(&config_path, &log_path, &mut NoAutostart);
    let (command_tx, _command_rx) = channel();
    let (_reply_tx, reply_rx) = channel();
    let (tray_event_tx, tray_event_rx) = channel();
    drop(tray_event_tx);
    let (menu_event_tx, menu_event_rx) = channel();
    drop(menu_event_tx);
    let host = package.host;
    let global_sync = moe_frame::global_sync::GlobalSyncState::new(sync.global_settings(), None);
    let app = super::FrameApp {
        core: moe_frame::app_core::FrameCore::new(
            package.core,
            moe_frame::gesture::GestureThresholds {
                drag_threshold: [6.0, 6.0],
                double_click_dist: [6.0, 6.0],
                double_click_ms: 500,
            },
        ),
        sync,
        command_tx,
        reply_rx,
        tray_event_rx,
        menu_event_rx,
        started: true,
        first_image_marked: true,
        texture: None,
        incoming: None,
        transition: None,
        hwnd: 0,
        press_window_pos: None,
        native_gesture: None,
        held_autoplay: None,
        tray: None,
        tray_tried: true,
        tray_state: None,
        exiting: false,
        settings_open: false,
        settings_positioned: false,
        pipeline: moe_frame::display_data::DisplayPipeline::new(),
        heal_repaint_until_ms: 0,
        stale_target_seen: None,
        geometry: moe_frame::window_geom::GeometryMachine::new(
            host.saved_geom,
            None,
            host.saved_position.is_some(),
        ),
        autostart: package.autostart,
        autostart_store: super::RegAutostartStore,
        appearance: host.appearance,
        window_snap: host.window_snap,
        dock: super::EdgeDockRuntime::new(host.edge_dock, false),
        move_targets: host.move_targets.clone(),
        toast: None,
        snap_detach_available: false,
        snap_anchor: Vec::new(),
        solo_drag: false,
        instance_number: host.instance_number,
        global_sync,
        frame: host.frame,
        frame_art_path: host.frame_art.clone(),
        frame_art: super::FrameArtHost::NotSelected,
        window_level: egui::WindowLevel::Normal,
        level_guard: moe_frame::level_guard::LevelGuard::new(),
        window_probe: moe_frame::window_probe::WindowProbe::new(),
        session: moe_frame::settings_session::SettingsSession::new(),
        debug_last_inner: None,
    };
    (app, temp)
}

fn run_app_frame(app: &mut super::FrameApp, ctx: &Context, events: Vec<Event>) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    output
}

fn run_app_frame_at(
    app: &mut super::FrameApp,
    ctx: &Context,
    time_secs: f64,
    events: Vec<Event>,
) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
        time: Some(time_secs),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    output
}

fn pointer_button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn painted_text_center(output: &egui::FullOutput, text: &str) -> Option<Pos2> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(shape) if shape.galley.text() == text => {
                Some(shape.pos + shape.galley.size() * 0.5)
            }
            _ => None,
        })
}

fn open_context_menu(app: &mut super::FrameApp, ctx: &Context) -> egui::FullOutput {
    let pos = Pos2::new(200.0, 150.0);
    run_app_frame(app, ctx, vec![Event::PointerMoved(pos)]);
    run_app_frame(
        app,
        ctx,
        vec![pointer_button(pos, PointerButton::Secondary, true)],
    );
    run_app_frame(
        app,
        ctx,
        vec![pointer_button(pos, PointerButton::Secondary, false)],
    );
    run_app_frame(app, ctx, Vec::new())
}

fn choose_menu_item(app: &mut super::FrameApp, ctx: &Context, label: &str) -> egui::FullOutput {
    let item = painted_text_center(&run_app_frame(app, ctx, Vec::new()), label)
        .expect("requested context-menu item is visible");
    run_app_frame(
        app,
        ctx,
        vec![
            Event::PointerMoved(item),
            pointer_button(item, PointerButton::Primary, true),
        ],
    );
    run_app_frame(
        app,
        ctx,
        vec![pointer_button(item, PointerButton::Primary, false)],
    )
}

/// 以指定焦点与时刻跑一帧（置顶守擂工单 01）：焦点经视口信息注入，
/// 时刻经 RawInput.time 注入（宿主 now_ms 的来源），无指针事件。
fn run_focus_frame(
    app: &mut super::FrameApp,
    ctx: &Context,
    focused: bool,
    time_secs: f64,
) -> egui::FullOutput {
    let mut viewports = egui::ViewportIdMap::default();
    viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            focused: Some(focused),
            ..Default::default()
        },
    );
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
        time: Some(time_secs),
        viewports,
        events: Vec::new(),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    output
}

fn has_window_level_command(output: &egui::FullOutput, level: egui::WindowLevel) -> bool {
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::WindowLevel(level))
}

fn has_geometry_command(output: &egui::FullOutput) -> bool {
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .iter()
        .any(|command| {
            matches!(
                command,
                egui::ViewportCommand::InnerSize(_) | egui::ViewportCommand::OuterPosition(_)
            )
        })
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
    assert_eq!(super::frame_ui::transparent_clear_color(), [0.0; 4]);
    let (app, temp) = test_app("clear-color");
    let via_trait = <super::FrameApp as eframe::App>::clear_color(&app, &egui::Visuals::default());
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

fn run_settings_frame(
    app: &mut super::FrameApp,
    ctx: &Context,
    events: Vec<Event>,
) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 900.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        app.run_settings_frame_headless(ui, 1_000);
    });
    output.textures_delta.clear();
    output
}

fn click_settings_text(app: &mut super::FrameApp, ctx: &Context, label: &str) -> egui::FullOutput {
    let output = run_settings_frame(app, ctx, Vec::new());
    let pos = painted_text_center(&output, label)
        .unwrap_or_else(|| panic!("expected settings text `{label}` to be painted"));
    run_settings_frame(
        app,
        ctx,
        vec![
            Event::PointerMoved(pos),
            pointer_button(pos, PointerButton::Primary, true),
        ],
    );
    run_settings_frame(
        app,
        ctx,
        vec![pointer_button(pos, PointerButton::Primary, false)],
    );
    run_settings_frame(app, ctx, Vec::new())
}

#[test]
fn context_menu_hides_snap_detach_item_when_edge_dock_is_active() {
    // 贴边停靠关闭时：满足吸附关系条件即显示「脱离吸附组」。
    let (mut off_app, off_temp) = test_app("edge-dock-menu-detach-off");
    let off_ctx = Context::default();
    off_app.snap_detach_available = true;
    off_app.dock.mode = moe_frame::edge_dock::EdgeDock::OFF;
    let off_menu = open_context_menu(&mut off_app, &off_ctx);
    assert!(painted_text_center(&off_menu, "脱离吸附组").is_some());
    let _ = std::fs::remove_dir_all(off_temp);

    // 贴边停靠开启时：隐藏「脱离吸附组」，其余常规菜单项保留。
    let (mut docked_app, docked_temp) = test_app("edge-dock-menu-detach-on");
    let docked_ctx = Context::default();
    docked_app.snap_detach_available = true;
    docked_app.dock.mode = moe_frame::edge_dock::EdgeDock::RIGHT;
    let docked_menu = open_context_menu(&mut docked_app, &docked_ctx);
    assert!(painted_text_center(&docked_menu, "脱离吸附组").is_none());
    assert!(painted_text_center(&docked_menu, "设置").is_some());
    assert!(painted_text_center(&docked_menu, "退出").is_some());
    let _ = std::fs::remove_dir_all(docked_temp);
}

#[test]
fn settings_ui_renders_edge_dock_five_buttons_toggles_states_and_shows_dormant_snap_hint() {
    let (mut app, temp) = test_app("edge-dock-settings-ui");
    let ctx = Context::default();
    let config_path = temp.join("config.toml");

    app.request_settings(&ctx);
    assert!(app.settings_open);

    let initial = run_settings_frame(&mut app, &ctx, Vec::new());
    for label in [
        "贴边停靠",
        "关闭",
        "相框靠左",
        "相框靠右",
        "相框靠上",
        "相框靠下",
        "窗口吸附",
    ] {
        assert!(
            painted_text_center(&initial, label).is_some(),
            "missing settings label: {label}"
        );
    }
    assert!(
        painted_text_center(&initial, "贴边停靠开启时暂不生效").is_none(),
        "hint must stay hidden while edge dock is off"
    );
    assert!(app.window_snap);

    // 点击「相框靠右」：即时生效落盘并展示「窗口吸附」休眠提示，原勾选保持 true。
    let after_right = click_settings_text(&mut app, &ctx, "相框靠右");
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::RIGHT);
    assert!(app.window_snap);
    assert!(painted_text_center(&after_right, "贴边停靠开启时暂不生效").is_some());
    let disk = std::fs::read_to_string(&config_path).unwrap();
    assert!(disk.contains("edge_dock = \"right\""), "{disk}");

    // 停靠开启期间仍可独立勾选/取消「窗口吸附」，互不改写。
    let after_snap_toggle = click_settings_text(&mut app, &ctx, "窗口吸附");
    assert!(!app.window_snap);
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::RIGHT);
    assert!(painted_text_center(&after_snap_toggle, "贴边停靠开启时暂不生效").is_some());

    // 组合成右上 → 覆盖为左上 → 再点靠上退回靠左 → 点「关闭」回 Off 且隐藏提示。
    click_settings_text(&mut app, &ctx, "相框靠上");
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::TOP_RIGHT);

    click_settings_text(&mut app, &ctx, "相框靠左");
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::TOP_LEFT);

    click_settings_text(&mut app, &ctx, "相框靠上");
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::LEFT);

    let after_off = click_settings_text(&mut app, &ctx, "关闭");
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::OFF);
    assert!(!app.window_snap);
    assert!(painted_text_center(&after_off, "贴边停靠开启时暂不生效").is_none());
    let disk = std::fs::read_to_string(&config_path).unwrap();
    assert!(disk.contains("edge_dock = \"off\""), "{disk}");

    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn passive_global_sync_edge_dock_updates_state_without_writing_config() {
    let (mut app, temp) = test_app("edge-dock-sync-readonly");
    let config_path = temp.join("config.toml");
    let before_bytes = std::fs::read(&config_path).unwrap();

    app.snap_detach_available = true;
    app.snap_anchor
        .push(moe_frame::snap_follow::AnchorEdge::Left);
    app.apply_edge_dock_from_sync(moe_frame::edge_dock::EdgeDock::TOP_RIGHT);

    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::TOP_RIGHT);
    assert!(app.dock.startup_applied);
    assert!(!app.snap_detach_available);
    assert!(app.snap_anchor.is_empty());
    assert_eq!(std::fs::read(&config_path).unwrap(), before_bytes);

    app.apply_edge_dock_from_sync(moe_frame::edge_dock::EdgeDock::OFF);
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::OFF);
    assert!(!app.dock.startup_applied);
    assert_eq!(std::fs::read(&config_path).unwrap(), before_bytes);

    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn first_poll_global_sync_defers_startup_dock_while_subsequent_sync_stays_passive() {
    let (mut app, temp) = test_app("edge-dock-startup-sync-race");
    let ctx = Context::default();
    let config_path = temp.join("config.toml");

    // 预热 egui 上下文，排除首帧初始化自带的 repaint_delay=0 干扰。
    for _ in 0..2 {
        let mut warmup = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
                ..Default::default()
            },
            |_| {},
        );
        warmup.textures_delta.clear();
    }

    assert!(!app.dock.first_sync_polled);
    assert!(!app.dock.startup_applied);
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::OFF);

    // 模拟本实例在 HWND 创建前读到 off，而另一实例在首帧 poll 前开启了贴边停靠：
    // 首轮 poll_global_sync 必须保留 startup_applied = false 并立即请求重绘以在下一帧完成落位。
    let mut store = moe_frame::config::ConfigStore::load(&config_path);
    store
        .set_edge_dock(moe_frame::edge_dock::EdgeDock::RIGHT)
        .expect("seed edge_dock");
    let mut frame1 = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            ..Default::default()
        },
        |ui| {
            app.poll_global_sync(ui.ctx(), 1_000);
        },
    );
    frame1.textures_delta.clear();
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::RIGHT);
    assert!(app.dock.first_sync_polled);
    assert!(!app.dock.startup_applied);
    assert_eq!(
        frame1.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        std::time::Duration::ZERO
    );

    // 消耗掉 egui request_repaint 自带的 1 帧额外 settle 重绘，再测后续稳态热同步。
    let mut drain = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            ..Default::default()
        },
        |_| {},
    );
    drain.textures_delta.clear();

    // 首帧之后再通过热同步收到新方向（发起方已用 DeferWindowPos 搬好可见窗）：
    // 走被动同步置 startup_applied = true，不请求额外回声重绘。
    app.dock.startup_applied = true;
    store
        .set_edge_dock(moe_frame::edge_dock::EdgeDock::BOTTOM_LEFT)
        .expect("switch edge_dock");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&config_path)
        .unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        .unwrap();
    let mut frame2 = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            ..Default::default()
        },
        |ui| {
            app.poll_global_sync(ui.ctx(), 2_000);
        },
    );
    frame2.textures_delta.clear();
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::BOTTOM_LEFT);
    assert!(app.dock.startup_applied);
    assert_ne!(
        frame2.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        std::time::Duration::ZERO
    );

    // 再验一次完整 ui() 路径的首帧竞态：同样在 first_sync_polled 首次转正时保留 startup_applied = false。
    let (mut ui_app, ui_temp) = test_app("edge-dock-startup-sync-ui");
    let ui_ctx = Context::default();
    let mut ui_store = moe_frame::config::ConfigStore::load(&ui_temp.join("config.toml"));
    ui_store
        .set_edge_dock(moe_frame::edge_dock::EdgeDock::TOP_LEFT)
        .expect("seed ui edge_dock");
    let _ = run_app_frame(&mut ui_app, &ui_ctx, Vec::new());
    assert_eq!(ui_app.dock.mode, moe_frame::edge_dock::EdgeDock::TOP_LEFT);
    assert!(ui_app.dock.first_sync_polled);
    assert!(!ui_app.dock.startup_applied);

    let _ = std::fs::remove_dir_all(ui_temp);
    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn resize_release_clears_native_gesture_before_observation_and_defers_autoplay() {
    let (mut app, temp) = test_app("edge-dock-resize-release");
    let ctx = Context::default();
    app.geometry.set_image_aspect(Some(1.0));
    app.dock.mode = moe_frame::edge_dock::EdgeDock::RIGHT;

    // 第 1 帧：进入缩放态（指针按下，GeometryMachine 记下 pointer_was_down）。
    let mut viewports = egui::ViewportIdMap::default();
    viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            outer_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            ..Default::default()
        },
    );
    let mut out1 = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            viewports,
            events: vec![pointer_button(
                Pos2::new(398.0, 150.0),
                PointerButton::Primary,
                true,
            )],
            ..Default::default()
        },
        |ui| {
            app.update_window_geometry_with(ui.ctx(), None);
        },
    );
    out1.textures_delta.clear();
    app.native_gesture = Some(super::NativeGesture::Resize);

    // 松手帧：frame_ui 顶部仍能见到 Resize 旗标推迟轮播，随后 update_window_geometry_with
    // 在构建观察前清掉 native_gesture 并立即产出宽高比锁定后的内尺寸请求。
    let outcome = super::snap_subclass::ModalGestureOutcome {
        kind: moe_frame::edge_dock::GestureKind::Resize,
        start_rect: moe_frame::snap::WindowRect::from_pos_size([0.0, 0.0], [400.0, 300.0]),
        final_rect: moe_frame::snap::WindowRect::from_pos_size([0.0, 0.0], [400.0, 200.0]),
        source_monitor: None,
    };
    let mut release_viewports = egui::ViewportIdMap::default();
    release_viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
            outer_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
            ..Default::default()
        },
    );
    let mut resizing_at_frame_top = false;
    let mut requested = None;
    let mut out2 = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
            viewports: release_viewports,
            ..Default::default()
        },
        |ui| {
            resizing_at_frame_top = app.native_gesture == Some(super::NativeGesture::Resize);
            app.core.set_autoplay_deferred(resizing_at_frame_top);
            requested = app.update_window_geometry_with(ui.ctx(), Some(outcome));
        },
    );
    out2.textures_delta.clear();
    assert!(resizing_at_frame_top);
    assert!(app.native_gesture.is_none());
    assert_eq!(requested, Some([200.0, 200.0]));

    // 下一帧尺寸落地后不再发出二次 SetInnerSize，且轮播不再受缩放期阻塞。
    let mut settled_viewports = egui::ViewportIdMap::default();
    settled_viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 200.0))),
            outer_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 200.0))),
            ..Default::default()
        },
    );
    let mut next_requested = None;
    let mut out3 = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 200.0))),
            viewports: settled_viewports,
            ..Default::default()
        },
        |ui| {
            next_requested = app.update_window_geometry_with(ui.ctx(), None);
        },
    );
    out3.textures_delta.clear();
    assert_eq!(next_requested, None);

    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn edge_dock_lifecycle_effects_update_visibility_resize_and_exit_state_cleanly() {
    let (mut app, temp) = test_app("edge-dock-lifecycle-effects");
    let ctx = Context::default();

    app.dock.mode = moe_frame::edge_dock::EdgeDock::RIGHT;
    app.dock.append_on_startup = true;
    app.dock.pending_resize = Some(super::PendingDockResize {
        pre_size: [480, 320],
        deadline_ms: 9_999,
    });

    // 隐藏效果：经行为核心关闭隐藏，发出 Visible(false) 并清掉待落地尺寸保护与手势残余。
    let hide_effects = app.core.handle(moe_frame::app_core::Intent::CloseRequested);
    app.dispatch(&ctx, hide_effects);
    assert!(!app.core.frame_visible());
    assert!(app.dock.pending_resize.is_none());
    assert_eq!(app.dock.mode, moe_frame::edge_dock::EdgeDock::RIGHT);

    // 隐藏态恢复默认：抑制中间 ShowFrame 重排并在恢复后保持状态一致。
    app.dock.startup_applied = false;
    app.dock.append_on_startup = true;
    let mut restored = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            ..Default::default()
        },
        |ui| {
            app.restore_default_geometry(ui.ctx());
        },
    );
    restored.textures_delta.clear();
    assert!(app.core.frame_visible());
    assert!(!app.dock.suppress_show_relayout);
    assert!(!app.dock.append_on_startup);
    assert!(app.dock.startup_applied);
    assert!(restored.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::Visible(true)));
    assert!(restored.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::InnerSize(Vec2::new(480.0, 320.0))));

    // 显示效果：清掉首帧队尾标记并置已落位标记，发出 Visible(true) + Focus。
    app.dock.startup_applied = false;
    app.dock.append_on_startup = true;
    app.dispatch(&ctx, vec![moe_frame::app_core::Effect::ShowFrame]);
    assert!(!app.dock.append_on_startup);
    assert!(app.dock.startup_applied);

    // 退出效果（含退出全部抑制标记）：正常进入 exiting 态。
    app.dock.suppress_exit_relayout = true;
    app.dispatch(&ctx, vec![moe_frame::app_core::Effect::Exit]);
    assert!(app.exiting);

    let _ = std::fs::remove_dir_all(temp);
}
