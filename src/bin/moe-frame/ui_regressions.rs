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
        hover_path: moe_frame::hover_path::HoverRevealState::new(),
        hover_frame: moe_frame::hover_path::HoverFrame::default(),
        test_open_image_sink: Some(Vec::new()),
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

fn seed_showing_image(
    app: &mut super::FrameApp,
    ctx: &Context,
    folder: &std::path::Path,
    image_path: &std::path::Path,
) {
    app.core.handle(moe_frame::app_core::Intent::FolderPicked(
        folder.to_path_buf(),
    ));
    app.core
        .handle(moe_frame::app_core::Intent::ScanCompleted(vec![
            image_path.to_path_buf()
        ]));
    app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(image_path.to_path_buf()),
        now_ms: 0,
    });
    let seq = app
        .pipeline
        .begin_load(moe_frame::loading::DisplayMode::Fit, [400, 300]);
    assert_eq!(
        app.pipeline.nav_reply(seq, Some(image_path)),
        moe_frame::display_data::NavDecision::Accept
    );
    app.pipeline.promote_incoming();
    let image = egui::ColorImage::filled([1, 1], Color32::WHITE);
    app.texture = Some(ctx.load_texture("test-image", image, egui::TextureOptions::LINEAR));
}

fn find_painted_text_alpha(output: &egui::FullOutput, text: &str) -> Option<u8> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(shape) if shape.galley.text() == text => Some(
                shape
                    .galley
                    .job
                    .sections
                    .first()
                    .map_or(shape.fallback_color.a(), |sec| sec.format.color.a()),
            ),
            _ => None,
        })
}

#[test]
fn hover_relative_path_dwells_fades_in_and_fades_out_in_minimal_appearance() {
    let (mut app, temp) = test_app("hover-path-minimal");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    let folder = temp.join("library");
    let image = folder.join("2025").join("夏").join("01.jpg");
    seed_showing_image(&mut app, &ctx, &folder, &image);
    let expected = r"2025\夏\01.jpg";

    // 进入画面区域（微动不重置）：299ms 前绝不出现，满 300ms + 150ms 淡入全显。
    let enter = run_app_frame_at(
        &mut app,
        &ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    assert_eq!(find_painted_text_alpha(&enter, expected), None);

    let inner_move = run_app_frame_at(
        &mut app,
        &ctx,
        1.200,
        vec![Event::PointerMoved(Pos2::new(205.0, 155.0))],
    );
    assert_eq!(find_painted_text_alpha(&inner_move, expected), None);

    let before_dwell = run_app_frame_at(&mut app, &ctx, 1.299, Vec::new());
    assert_eq!(find_painted_text_alpha(&before_dwell, expected), None);

    // 淡入半程（1.300 + 0.075 = 1.375）：半透明显现。
    run_app_frame_at(&mut app, &ctx, 1.300, Vec::new());
    let mid_fade_in = run_app_frame_at(&mut app, &ctx, 1.375, Vec::new());
    let mid_alpha =
        find_painted_text_alpha(&mid_fade_in, expected).expect("expected capsule mid fade-in");
    assert!(mid_alpha > 80 && mid_alpha < 180, "alpha={mid_alpha}");

    // 满 150ms（1.450）：全显不透明度 255，位于画面底部居中。
    let full = run_app_frame_at(&mut app, &ctx, 1.450, Vec::new());
    assert_eq!(find_painted_text_alpha(&full, expected), Some(255));
    let center = painted_text_center(&full, expected).unwrap();
    assert!((center.x - 200.0).abs() < 2.0, "center={center:?}");
    assert!(center.y > 240.0 && center.y < 295.0, "center={center:?}");

    // 全显态切换当前图：路径文字立即更新为新图且不打断当前显现状态（仍保持 255）。
    let next_image = folder.join("2025").join("秋").join("02.png");
    seed_showing_image(&mut app, &ctx, &folder, &next_image);
    let next_expected = r"2025\秋\02.png";
    let switched = run_app_frame_at(&mut app, &ctx, 1.500, Vec::new());
    assert_eq!(find_painted_text_alpha(&switched, next_expected), Some(255));
    assert_eq!(find_painted_text_alpha(&switched, expected), None);

    // 移出窗口（PointerGone）：120ms 淡出，半程约 128，满 120ms 完全消失。
    run_app_frame_at(&mut app, &ctx, 2.000, vec![Event::PointerGone]);
    let mid_fade_out = run_app_frame_at(&mut app, &ctx, 2.060, Vec::new());
    let out_alpha = find_painted_text_alpha(&mid_fade_out, next_expected)
        .expect("expected capsule mid fade-out");
    assert!(out_alpha > 80 && out_alpha < 180, "alpha={out_alpha}");

    let gone = run_app_frame_at(&mut app, &ctx, 2.120, Vec::new());
    assert_eq!(find_painted_text_alpha(&gone, next_expected), None);

    let _ = std::fs::remove_dir_all(temp);
}

fn run_app_frame_sized_at(
    app: &mut super::FrameApp,
    ctx: &Context,
    size: Vec2,
    time_secs: f64,
    events: Vec<Event>,
) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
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

fn find_painted_text_shape(
    output: &egui::FullOutput,
    predicate: impl Fn(&str) -> bool,
) -> Option<(String, Rect, Rect)> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(shape) if predicate(shape.galley.text()) => Some((
                shape.galley.text().to_owned(),
                Rect::from_min_size(shape.pos, shape.galley.size()),
                clipped.clip_rect,
            )),
            _ => None,
        })
}

#[test]
fn hover_relative_path_respects_image_rect_and_clipping_in_builtin_and_custom_appearances() {
    // 1. 内置画框：框宽 14 + 卡纸宽 20 = 四边内距 34，400x300 下的 image_rect = [34..366, 34..266]。
    let (mut builtin_app, builtin_temp) = test_app("hover-path-builtin");
    let builtin_ctx = Context::default();
    builtin_app.appearance = moe_frame::config::AppearanceMode::Builtin;
    builtin_app.frame = moe_frame::config::BuiltinFrame {
        preset: moe_frame::config::FramePreset::Walnut,
        frame_width: 14.0,
        mat_width: 20.0,
    };
    let b_folder = builtin_temp.join("library");
    let b_img = b_folder.join("Albums").join("01.jpg");
    seed_showing_image(&mut builtin_app, &builtin_ctx, &b_folder, &b_img);
    let b_expected = r"Albums\01.jpg";

    // 停留在左侧框体或底部卡纸边缘超过 300ms+150ms：绝不触发。
    run_app_frame_at(
        &mut builtin_app,
        &builtin_ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(16.0, 150.0))],
    );
    let on_frame_edge = run_app_frame_at(
        &mut builtin_app,
        &builtin_ctx,
        1.600,
        vec![Event::PointerMoved(Pos2::new(200.0, 285.0))],
    );
    assert_eq!(find_painted_text_alpha(&on_frame_edge, b_expected), None);

    // 移入画面区域并停留 450ms：严格绘制并裁剪在 image_rect 内。
    run_app_frame_at(
        &mut builtin_app,
        &builtin_ctx,
        2.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut builtin_app, &builtin_ctx, 2.300, Vec::new());
    let builtin_visible = run_app_frame_at(&mut builtin_app, &builtin_ctx, 2.450, Vec::new());
    let (_, text_rect, clip_rect) = find_painted_text_shape(&builtin_visible, |t| t == b_expected)
        .expect("builtin image_rect hover must paint relative path");
    let builtin_image_rect = Rect::from_min_max(Pos2::new(34.0, 34.0), Pos2::new(366.0, 266.0));
    assert!(
        builtin_image_rect.contains_rect(text_rect),
        "text_rect={text_rect:?} not inside {builtin_image_rect:?}"
    );
    assert_eq!(clip_rect, builtin_image_rect);

    // 移回卡纸边界：立即开始淡出并于 120ms 后消失。
    run_app_frame_at(
        &mut builtin_app,
        &builtin_ctx,
        3.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 285.0))],
    );
    let builtin_gone = run_app_frame_at(&mut builtin_app, &builtin_ctx, 3.120, Vec::new());
    assert_eq!(find_painted_text_alpha(&builtin_gone, b_expected), None);
    let _ = std::fs::remove_dir_all(builtin_temp);

    // 2. 自定义相框图：400x300 画框内洞 [40..360, 30..230]（拍立得式宽下边 70px）。
    let (mut custom_app, custom_temp) = test_app("hover-path-custom");
    let custom_ctx = Context::default();
    custom_app.appearance = moe_frame::config::AppearanceMode::Custom;
    custom_app.frame_art = super::FrameArtHost::Loaded {
        analysis: moe_frame::frame_art::FrameArtAnalysis {
            art_size: [400, 300],
            hole: moe_frame::frame_art::HoleRect {
                x: 40,
                y: 30,
                width: 320,
                height: 200,
            },
        },
        pixels: Some(vec![255; 400 * 300 * 4]),
        texture: None,
    };
    let c_folder = custom_temp.join("library");
    let c_img = c_folder.join("Custom").join("art.png");
    seed_showing_image(&mut custom_app, &custom_ctx, &c_folder, &c_img);
    let c_expected = r"Custom\art.png";

    // 悬停在下方 70px 相框图边区：不触发。
    run_app_frame_at(
        &mut custom_app,
        &custom_ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 265.0))],
    );
    let on_art_border = run_app_frame_at(&mut custom_app, &custom_ctx, 1.600, Vec::new());
    assert_eq!(find_painted_text_alpha(&on_art_border, c_expected), None);

    // 移入透明洞画面区域并停留 450ms：绘制在洞内底部且裁剪矩形等于洞矩形。
    run_app_frame_at(
        &mut custom_app,
        &custom_ctx,
        2.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 140.0))],
    );
    run_app_frame_at(&mut custom_app, &custom_ctx, 2.300, Vec::new());
    let custom_visible = run_app_frame_at(&mut custom_app, &custom_ctx, 2.450, Vec::new());
    let (_, text_rect, clip_rect) = find_painted_text_shape(&custom_visible, |t| t == c_expected)
        .expect("custom art hole hover must paint relative path");
    let custom_image_rect = Rect::from_min_max(Pos2::new(40.0, 30.0), Pos2::new(360.0, 230.0));
    assert!(
        custom_image_rect.contains_rect(text_rect),
        "text_rect={text_rect:?} not inside {custom_image_rect:?}"
    );
    assert_eq!(clip_rect, custom_image_rect);
    let _ = std::fs::remove_dir_all(custom_temp);
}

#[test]
fn hover_relative_path_elides_long_paths_and_skips_extreme_small_or_empty_frames() {
    // 1. 窄相框内单行省略：显示保留 …\ 与 .png 扩展名的单行文本。
    let (mut app, temp) = test_app("hover-path-elide-small");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    let folder = temp.join("library");
    let image = folder
        .join("2025")
        .join("VeryLongDirectoryName")
        .join("AnotherNestedFolder")
        .join("ExtremelyLongArtworkFileName_FinalVersion.png");
    seed_showing_image(&mut app, &ctx, &folder, &image);

    let narrow = Vec2::new(160.0, 140.0);
    run_app_frame_sized_at(
        &mut app,
        &ctx,
        narrow,
        1.000,
        vec![Event::PointerMoved(Pos2::new(80.0, 70.0))],
    );
    run_app_frame_sized_at(&mut app, &ctx, narrow, 1.300, Vec::new());
    let elided_out = run_app_frame_sized_at(&mut app, &ctx, narrow, 1.450, Vec::new());
    let (shown_text, text_rect, _) = find_painted_text_shape(&elided_out, |t| t.contains('…'))
        .expect("narrow window should paint single-line elided path");
    assert!(shown_text.ends_with(".png"), "got {shown_text}");
    assert!(
        text_rect.width() <= narrow.x,
        "overflow width: {text_rect:?}"
    );
    assert!(
        text_rect.height() < 30.0,
        "must remain single line: {text_rect:?}"
    );

    // 2. 极端窄小窗口：安全跳过绘制，绝不破版或溢出。
    let tiny = Vec2::new(48.0, 32.0);
    run_app_frame_sized_at(
        &mut app,
        &ctx,
        tiny,
        2.000,
        vec![Event::PointerMoved(Pos2::new(24.0, 16.0))],
    );
    run_app_frame_sized_at(&mut app, &ctx, tiny, 2.300, Vec::new());
    let tiny_out = run_app_frame_sized_at(&mut app, &ctx, tiny, 2.450, Vec::new());
    assert!(
        find_painted_text_shape(&tiny_out, |t| t.contains(".png") || t.contains('…')).is_none(),
        "extreme tiny window must skip painting path capsule"
    );
    let _ = std::fs::remove_dir_all(temp);

    // 3. 无图空状态：不触发状态机，不绘制任何路径胶囊。
    let (mut empty_app, empty_temp) = test_app("hover-path-empty");
    let empty_ctx = Context::default();
    empty_app.appearance = moe_frame::config::AppearanceMode::Minimal;
    run_app_frame_at(
        &mut empty_app,
        &empty_ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut empty_app, &empty_ctx, 1.300, Vec::new());
    let empty_out = run_app_frame_at(&mut empty_app, &empty_ctx, 1.500, Vec::new());
    assert_eq!(empty_app.hover_frame.opacity, 0.0);
    assert_eq!(
        empty_app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    // 只有空状态居中提示，无任何路径胶囊绘制。
    assert!(painted_text_center(&empty_out, "右键打开设置，选择图库文件夹").is_some());
    assert!(find_painted_text_shape(&empty_out, |t| t != "右键打开设置，选择图库文件夹").is_none());
    let _ = std::fs::remove_dir_all(empty_temp);
}

#[test]
fn hover_relative_path_capsule_passes_through_left_drag_and_right_context_menu() {
    let (mut app, temp) = test_app("hover-path-passthrough");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    let folder = temp.join("library");
    let image = folder.join("Fav").join("pass.png");
    seed_showing_image(&mut app, &ctx, &folder, &image);
    // 暂停自动轮播，额外校验全显稳态返回 HoverWakeup::None（零重绘）。
    app.core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let expected = r"Fav\pass.png";

    let hover_until_visible = |app: &mut super::FrameApp, start_secs: f64, pos: Pos2| {
        run_app_frame_at(app, &ctx, start_secs, vec![Event::PointerMoved(pos)]);
        run_app_frame_at(app, &ctx, start_secs + 0.300, Vec::new());
        run_app_frame_at(app, &ctx, start_secs + 0.450, Vec::new())
    };

    let visible = hover_until_visible(&mut app, 1.000, Pos2::new(200.0, 150.0));
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    let capsule_pos = painted_text_center(&visible, expected)
        .expect("capsule must be visible before pass-through checks");

    // 浮层全显且光标移到胶囊位置上时，胶囊不得创建顶层拦截 Area 或占用指针。
    let over_capsule = run_app_frame_at(
        &mut app,
        &ctx,
        1.460,
        vec![Event::PointerMoved(capsule_pos)],
    );
    assert_eq!(find_painted_text_alpha(&over_capsule, expected), Some(255));
    assert!(
        ctx.layer_id_at(capsule_pos)
            .is_none_or(|layer| layer.order == egui::Order::Background),
        "hover capsule must not register an overlay area over capsule_pos"
    );
    assert!(!ctx.egui_is_using_pointer());
    assert!(!egui::Popup::is_any_open(&ctx));

    // 1. 直接在路径胶囊落点位置左键按下并拖动：照常触发相框拖动且不误触发打开原图。
    let press_out = run_app_frame_at(
        &mut app,
        &ctx,
        1.500,
        vec![pointer_button(capsule_pos, PointerButton::Primary, true)],
    );
    assert!(
        press_out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::StartDrag),
        "left press over capsule must trigger StartDrag"
    );
    assert!(matches!(
        app.native_gesture,
        Some(super::NativeGesture::Move)
    ));
    let dragged_pos = capsule_pos + Vec2::new(20.0, 0.0);
    run_app_frame_at(
        &mut app,
        &ctx,
        1.520,
        vec![Event::PointerMoved(dragged_pos)],
    );
    run_app_frame_at(
        &mut app,
        &ctx,
        1.550,
        vec![pointer_button(dragged_pos, PointerButton::Primary, false)],
    );
    assert!(app.native_gesture.is_none());
    assert_eq!(app.test_open_image_sink.as_deref(), Some(&[][..]));

    // 2. 再次悬停至胶囊全显，在 capsule_pos 原位单击/双击：透传至 FrameCore 并于双击窗口内触发 Effect::OpenImage。
    let visible_again = hover_until_visible(&mut app, 2.000, capsule_pos);
    assert_eq!(find_painted_text_alpha(&visible_again, expected), Some(255));
    assert!(ctx
        .layer_id_at(capsule_pos)
        .is_none_or(|layer| layer.order == egui::Order::Background));

    run_app_frame_at(
        &mut app,
        &ctx,
        2.500,
        vec![pointer_button(capsule_pos, PointerButton::Primary, true)],
    );
    run_app_frame_at(
        &mut app,
        &ctx,
        2.530,
        vec![pointer_button(capsule_pos, PointerButton::Primary, false)],
    );
    assert_eq!(app.test_open_image_sink.as_deref(), Some(&[][..]));

    run_app_frame_at(
        &mut app,
        &ctx,
        2.600,
        vec![pointer_button(capsule_pos, PointerButton::Primary, true)],
    );
    run_app_frame_at(
        &mut app,
        &ctx,
        2.630,
        vec![pointer_button(capsule_pos, PointerButton::Primary, false)],
    );
    assert_eq!(
        app.test_open_image_sink.as_deref(),
        Some(std::slice::from_ref(&image))
    );
    assert!(app.native_gesture.is_none());

    // 3. 再次悬停至胶囊全显，直接在路径胶囊落点位置单击右键：照常弹出相框右键菜单。
    let visible_for_menu = hover_until_visible(&mut app, 3.200, capsule_pos);
    assert_eq!(
        find_painted_text_alpha(&visible_for_menu, expected),
        Some(255)
    );
    run_app_frame_at(
        &mut app,
        &ctx,
        3.700,
        vec![pointer_button(capsule_pos, PointerButton::Secondary, true)],
    );
    run_app_frame_at(
        &mut app,
        &ctx,
        3.750,
        vec![pointer_button(capsule_pos, PointerButton::Secondary, false)],
    );
    let menu_out = run_app_frame_at(&mut app, &ctx, 3.800, Vec::new());
    assert!(painted_text_center(&menu_out, "上一张").is_some());
    assert!(painted_text_center(&menu_out, "下一张").is_some());
    assert!(painted_text_center(&menu_out, "设置").is_some());

    let _ = std::fs::remove_dir_all(temp);
}

fn seed_two_image_library(
    app: &mut super::FrameApp,
    ctx: &Context,
    folder: &std::path::Path,
    first: &std::path::Path,
    second: &std::path::Path,
) {
    app.core.handle(moe_frame::app_core::Intent::FolderPicked(
        folder.to_path_buf(),
    ));
    app.core
        .handle(moe_frame::app_core::Intent::ScanCompleted(vec![
            first.to_path_buf(),
            second.to_path_buf(),
        ]));
    app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(first.to_path_buf()),
        now_ms: 0,
    });
    let seq = app
        .pipeline
        .begin_load(moe_frame::loading::DisplayMode::Fit, [400, 300]);
    assert_eq!(
        app.pipeline.nav_reply(seq, Some(first)),
        moe_frame::display_data::NavDecision::Accept
    );
    app.pipeline.promote_incoming();
    let image = egui::ColorImage::filled([1, 1], Color32::WHITE);
    app.texture = Some(ctx.load_texture("test-first", image, egui::TextureOptions::LINEAR));
}

#[test]
fn hover_relative_path_switches_immediately_to_transition_target_without_resetting_reveal() {
    let (mut app, temp) = test_app("hover-path-transition-target");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::AnimationSelected(
            moe_frame::config::Animation::Curl,
        ));
    let folder = temp.join("library");
    let first = folder.join("2025").join("first.jpg");
    let second = folder.join("2025").join("second.png");
    seed_two_image_library(&mut app, &ctx, &folder, &first, &second);
    let initial_deadline = app.core.next_deadline_ms();
    assert!(app.core.is_playing() && initial_deadline.is_some());

    // 1. 全显态启动切换动画：立即显示目标新图路径且保持全显不重置，且悬停不暂停自动轮播。
    run_app_frame_at(
        &mut app,
        &ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut app, &ctx, 1.300, Vec::new());
    let visible = run_app_frame_at(&mut app, &ctx, 1.450, Vec::new());
    assert_eq!(
        find_painted_text_alpha(&visible, r"2025\first.jpg"),
        Some(255)
    );
    assert!(app.core.is_playing());
    assert_eq!(app.core.next_deadline_ms(), initial_deadline);

    let nav_effects = app.core.handle(moe_frame::app_core::Intent::NextRequested);
    app.dispatch(&ctx, nav_effects);
    let loaded_img = egui::ColorImage::filled([1, 1], Color32::RED);
    app.incoming = Some(ctx.load_texture("test-second", loaded_img, egui::TextureOptions::LINEAR));
    let start_effects = app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(second.clone()),
        now_ms: 1_500,
    });
    app.dispatch(&ctx, start_effects);

    assert!(app.transition.is_some());
    assert_eq!(
        app.core.view(),
        moe_frame::app_core::View::Showing(first.clone())
    );

    let during_transition = run_app_frame_at(&mut app, &ctx, 1.650, Vec::new());
    assert!(app.transition.is_some());
    assert_eq!(
        find_painted_text_alpha(&during_transition, r"2025\second.png"),
        Some(255),
        "transition frame must immediately display target path without resetting opacity"
    );
    assert_eq!(
        find_painted_text_alpha(&during_transition, r"2025\first.jpg"),
        None
    );

    // 2. 切换动画完成提交后：保持显示新图路径，不闪烁不重置。
    let after_transition = run_app_frame_at(&mut app, &ctx, 2.250, Vec::new());
    assert!(app.transition.is_none());
    assert_eq!(
        app.core.view(),
        moe_frame::app_core::View::Showing(second.clone())
    );
    assert_eq!(
        find_painted_text_alpha(&after_transition, r"2025\second.png"),
        Some(255)
    );

    // 3. 淡入途中启动切换动画：直接切换文本且保持淡入进度连贯递增。
    app.hover_path = moe_frame::hover_path::HoverRevealState::new();
    app.hover_frame = moe_frame::hover_path::HoverFrame::default();
    run_app_frame_at(
        &mut app,
        &ctx,
        3.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut app, &ctx, 3.300, Vec::new());
    let mid_fade = run_app_frame_at(&mut app, &ctx, 3.360, Vec::new());
    let alpha_before = find_painted_text_alpha(&mid_fade, r"2025\second.png")
        .expect("mid fade-in capsule must be visible");
    assert!(alpha_before > 50 && alpha_before < 160);

    let back_effects = app.core.handle(moe_frame::app_core::Intent::PrevRequested);
    app.dispatch(&ctx, back_effects);
    let loaded_first = egui::ColorImage::filled([1, 1], Color32::BLUE);
    app.incoming = Some(ctx.load_texture(
        "test-first-back",
        loaded_first,
        egui::TextureOptions::LINEAR,
    ));
    let back_start = app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(first.clone()),
        now_ms: 3_370,
    });
    app.dispatch(&ctx, back_start);
    let mid_fade_transition = run_app_frame_at(&mut app, &ctx, 3.400, Vec::new());
    let alpha_after = find_painted_text_alpha(&mid_fade_transition, r"2025\first.jpg")
        .expect("mid fade-in transition must immediately show new target path");
    assert!(
        alpha_after > alpha_before,
        "opacity must keep rising smoothly: before={alpha_before}, after={alpha_after}"
    );

    // 4. 移走/回到空状态：即使处于切换动画或可见态，空状态立即清零隐藏浮层。
    app.apply_image_removed(&ctx, second);
    app.apply_image_removed(&ctx, first);
    let empty_frame = run_app_frame_at(&mut app, &ctx, 3.500, Vec::new());
    assert_eq!(app.core.view(), moe_frame::app_core::View::Empty);
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(
        find_painted_text_alpha(&empty_frame, r"2025\first.jpg"),
        None
    );
    assert_eq!(
        find_painted_text_alpha(&empty_frame, r"2025\second.png"),
        None
    );

    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn hover_relative_path_yields_to_toast_and_rearms_dwell_after_toast_expires() {
    let (mut app, temp) = test_app("hover-path-toast-yield");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let folder = temp.join("library");
    let image = folder.join("Albums").join("toast.jpg");
    seed_showing_image(&mut app, &ctx, &folder, &image);
    let expected = r"Albums\toast.jpg";

    // 先悬停至全显。
    run_app_frame_at(
        &mut app,
        &ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut app, &ctx, 1.300, Vec::new());
    let visible = run_app_frame_at(&mut app, &ctx, 1.450, Vec::new());
    assert_eq!(find_painted_text_alpha(&visible, expected), Some(255));

    // 显示 1.5s 轻提示期间：路径浮层立即隐藏让位，只显示轻提示。
    app.show_toast("已移入回收站", 1_500);
    let during_toast = run_app_frame_at(&mut app, &ctx, 1.600, Vec::new());
    assert!(painted_text_center(&during_toast, "已移入回收站").is_some());
    assert_eq!(find_painted_text_alpha(&during_toast, expected), None);
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    let just_before_expiry = run_app_frame_at(&mut app, &ctx, 2.999, Vec::new());
    assert!(painted_text_center(&just_before_expiry, "已移入回收站").is_some());
    assert_eq!(find_painted_text_alpha(&just_before_expiry, expected), None);

    // 轻提示在 3.000s 到期清除：指针仍在画面区内，状态机重新预约 300ms 停留等待期。
    let at_expiry = run_app_frame_at(&mut app, &ctx, 3.000, Vec::new());
    assert!(app.toast.is_none());
    assert!(painted_text_center(&at_expiry, "已移入回收站").is_none());
    assert_eq!(find_painted_text_alpha(&at_expiry, expected), None);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::DwellUntil(3_300)
    );

    // 未满新 300ms 不出现；满 300ms + 150ms 后平滑恢复全显。
    let before_rearm = run_app_frame_at(&mut app, &ctx, 3.299, Vec::new());
    assert_eq!(find_painted_text_alpha(&before_rearm, expected), None);
    run_app_frame_at(&mut app, &ctx, 3.300, Vec::new());
    let rearmed = run_app_frame_at(&mut app, &ctx, 3.450, Vec::new());
    assert_eq!(find_painted_text_alpha(&rearmed, expected), Some(255));

    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn hover_relative_path_suppresses_and_resets_on_drag_resize_context_menu_and_hide_to_tray() {
    let (mut app, temp) = test_app("hover-path-suppressions");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let folder = temp.join("library");
    let image = folder.join("Albums").join("suppress.png");
    seed_showing_image(&mut app, &ctx, &folder, &image);
    let expected = r"Albums\suppress.png";

    let hover_to_visible = |app: &mut super::FrameApp, base_secs: f64| {
        run_app_frame_at(
            app,
            &ctx,
            base_secs,
            vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
        );
        run_app_frame_at(app, &ctx, base_secs + 0.300, Vec::new());
        let vis = run_app_frame_at(app, &ctx, base_secs + 0.450, Vec::new());
        assert_eq!(find_painted_text_alpha(&vis, expected), Some(255));
    };

    // 1. 右键菜单展开：帧尾同步立即清零并请求重绘，次帧在菜单打开期间不再绘制路径浮层。
    hover_to_visible(&mut app, 1.000);
    run_app_frame_at(
        &mut app,
        &ctx,
        1.500,
        vec![pointer_button(
            Pos2::new(200.0, 150.0),
            PointerButton::Secondary,
            true,
        )],
    );
    let menu_open_frame = run_app_frame_at(
        &mut app,
        &ctx,
        1.550,
        vec![pointer_button(
            Pos2::new(200.0, 150.0),
            PointerButton::Secondary,
            false,
        )],
    );
    assert!(egui::Popup::is_any_open(&ctx));
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(
        menu_open_frame.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        std::time::Duration::ZERO
    );
    let menu_visible = run_app_frame_at(&mut app, &ctx, 1.560, Vec::new());
    assert!(painted_text_center(&menu_visible, "上一张").is_some());
    assert_eq!(find_painted_text_alpha(&menu_visible, expected), None);

    // 关闭菜单后回到 300ms 重计，不残留原可见态。
    run_app_frame_at(
        &mut app,
        &ctx,
        1.600,
        vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let after_menu = run_app_frame_at(&mut app, &ctx, 1.650, Vec::new());
    assert!(!egui::Popup::is_any_open(&ctx));
    assert_eq!(find_painted_text_alpha(&after_menu, expected), None);

    // 2. 拖动（NativeGesture::Move）：左键按下进入拖动即立刻清零并请求重绘。
    hover_to_visible(&mut app, 2.000);
    let drag_start = run_app_frame_at(
        &mut app,
        &ctx,
        2.500,
        vec![
            Event::PointerMoved(Pos2::new(200.0, 150.0)),
            pointer_button(Pos2::new(200.0, 150.0), PointerButton::Primary, true),
        ],
    );
    assert!(matches!(
        app.native_gesture,
        Some(super::NativeGesture::Move)
    ));
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(
        drag_start.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        std::time::Duration::ZERO
    );
    let drag_next = run_app_frame_at(&mut app, &ctx, 2.520, Vec::new());
    assert_eq!(find_painted_text_alpha(&drag_next, expected), None);
    run_app_frame_at(
        &mut app,
        &ctx,
        2.550,
        vec![pointer_button(
            Pos2::new(200.0, 150.0),
            PointerButton::Primary,
            false,
        )],
    );

    // 3. 拖边缩放（NativeGesture::Resize）：极简外观下在边沿 2px 处按下立即清零并抑制。
    hover_to_visible(&mut app, 3.000);
    let resize_start = run_app_frame_at(
        &mut app,
        &ctx,
        3.500,
        vec![
            Event::PointerMoved(Pos2::new(2.0, 150.0)),
            pointer_button(Pos2::new(2.0, 150.0), PointerButton::Primary, true),
        ],
    );
    assert!(matches!(
        app.native_gesture,
        Some(super::NativeGesture::Resize)
    ));
    assert!(app.hover_path_suppressed(&ctx));
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(
        resize_start.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        std::time::Duration::ZERO
    );
    run_app_frame_at(
        &mut app,
        &ctx,
        3.550,
        vec![pointer_button(
            Pos2::new(2.0, 150.0),
            PointerButton::Primary,
            false,
        )],
    );

    // 4. 关闭隐藏到托盘（CloseRequested / HideFrame）与恢复显示：隐藏立即清零，重显后无旧态残留。
    hover_to_visible(&mut app, 4.000);
    let mut close_viewports = egui::ViewportIdMap::default();
    close_viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            events: vec![egui::ViewportEvent::Close],
            ..Default::default()
        },
    );
    let mut close_out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            time: Some(4.500),
            viewports: close_viewports,
            ..Default::default()
        },
        |ui| {
            eframe::App::ui(&mut app, ui, &mut eframe::Frame::_new_kittest());
        },
    );
    close_out.textures_delta.clear();
    assert!(!app.core.frame_visible());
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(find_painted_text_alpha(&close_out, expected), None);

    // 恢复显示且指针移走：无旧可见态残留。
    let show_effects = app
        .core
        .handle(moe_frame::app_core::Intent::SetFrameVisibleRequested { visible: true });
    app.dispatch(&ctx, show_effects);
    assert!(app.core.frame_visible());
    let reshown = run_app_frame_at(&mut app, &ctx, 4.600, vec![Event::PointerGone]);
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(find_painted_text_alpha(&reshown, expected), None);

    let _ = std::fs::remove_dir_all(temp);
}

fn run_unfocused_hover_frame_at(
    app: &mut super::FrameApp,
    ctx: &Context,
    time_secs: f64,
    events: Vec<Event>,
) -> egui::FullOutput {
    let mut viewports = egui::ViewportIdMap::default();
    viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            focused: Some(false),
            ..Default::default()
        },
    );
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
        time: Some(time_secs),
        viewports,
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    output
}

#[test]
fn hover_relative_path_fades_out_to_zero_redraw_on_pointer_leave_and_supports_unfocused_hover() {
    let (mut app, temp) = test_app("hover-path-leave-unfocused");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let folder = temp.join("library");
    let image = folder.join("Unfocused").join("leave.jpg");
    seed_showing_image(&mut app, &ctx, &folder, &image);
    let expected = r"Unfocused\leave.jpg";

    // 1. 失焦（未激活）窗口照常响应悬停并进入全显零重绘稳态。
    run_unfocused_hover_frame_at(
        &mut app,
        &ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_unfocused_hover_frame_at(&mut app, &ctx, 1.300, Vec::new());
    let unfocused_visible = run_unfocused_hover_frame_at(&mut app, &ctx, 1.450, Vec::new());
    assert_eq!(
        find_painted_text_alpha(&unfocused_visible, expected),
        Some(255)
    );
    assert_eq!(app.hover_frame.opacity, 1.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(
        super::frame_ui::next_frame_delay(
            app.core.frame_visible(),
            app.pipeline.load_in_flight(),
            app.heal_repaint_until_ms,
            app.transition.as_ref().map(|t| t.deadline_ms()),
            app.hover_frame.wakeup,
            None,
            None,
            app.core.next_deadline_ms(),
            1_450,
        ),
        None
    );

    // 2. egui PointerGone 离开：120ms 淡出归零并回到无唤醒零重绘基线。
    run_unfocused_hover_frame_at(&mut app, &ctx, 2.000, vec![Event::PointerGone]);
    let mid_out = run_unfocused_hover_frame_at(&mut app, &ctx, 2.060, Vec::new());
    let mid_alpha = find_painted_text_alpha(&mid_out, expected)
        .expect("expected capsule mid fade-out after pointer leave");
    assert!(mid_alpha > 80 && mid_alpha < 180, "alpha={mid_alpha}");
    assert!(matches!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::AnimateUntil(2_120)
    ));

    let gone = run_unfocused_hover_frame_at(&mut app, &ctx, 2.120, Vec::new());
    assert_eq!(find_painted_text_alpha(&gone, expected), None);
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );
    assert_eq!(
        super::frame_ui::next_frame_delay(
            app.core.frame_visible(),
            app.pipeline.load_in_flight(),
            app.heal_repaint_until_ms,
            app.transition.as_ref().map(|t| t.deadline_ms()),
            app.hover_frame.wakeup,
            None,
            None,
            app.core.next_deadline_ms(),
            2_120,
        ),
        None
    );

    // 3. Win32 WM_MOUSELEAVE 离开口径（hwnd != 0）：Win32 时序权威，
    // 即便 egui 仍保留（或同帧带有）image_rect 内的 hover_pos，pointer_left = true 也强制判定离开并淡出归零。
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
    let inside = Pos2::new(200.0, 150.0);
    assert!(!super::app::resolve_hover_inside_image(
        1,
        rect,
        Some(inside),
        true
    ));
    assert!(super::app::resolve_hover_inside_image(
        1,
        rect,
        Some(inside),
        false
    ));
    assert!(!super::app::resolve_hover_inside_image(
        1, rect, None, false
    ));
    // 无头测试（hwnd == 0）只看 egui hover_pos，忽略 Win32 离开标志。
    assert!(super::app::resolve_hover_inside_image(
        0,
        rect,
        Some(inside),
        true
    ));

    // 真实上下文带残留 hover_pos（甚至同帧带有缓冲 Event::PointerMoved）驱动状态机，验证 Win32 离开标志驱动淡出归零。
    app.hwnd = 1;
    let step = |app: &mut super::FrameApp, time_secs: f64, events: Vec<Event>, win32_left: bool| {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(rect),
                time: Some(time_secs),
                events,
                ..Default::default()
            },
            |ui| {
                app.update_hover_path_for(ui.ctx(), rect, (time_secs * 1000.0) as u64, win32_left);
                if win32_left {
                    assert!(
                        ui.ctx()
                            .input(|input| input.pointer.hover_pos())
                            .is_some_and(|pos| rect.contains(pos)),
                        "precondition: egui still retains hover_pos inside image_rect"
                    );
                }
            },
        );
        out.textures_delta.clear();
    };
    step(&mut app, 3.000, vec![Event::PointerMoved(inside)], false);
    step(&mut app, 3.300, Vec::new(), false);
    step(&mut app, 3.450, Vec::new(), false);
    assert_eq!(app.hover_frame.opacity, 1.0);

    // 快进快出竞态：同帧既带缓冲 Event::PointerMoved(inside)（egui hover_pos 仍在 image_rect 内），
    // 又因更新的 Win32 WM_MOUSELEAVE 置有 pointer_left = true——绝不得被缓冲 PointerMoved 覆盖，必须淡出归零。
    step(&mut app, 4.000, vec![Event::PointerMoved(inside)], true);
    assert_eq!(app.hover_frame.opacity, 1.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::AnimateUntil(4_120)
    );
    step(&mut app, 4.060, vec![Event::PointerMoved(inside)], true);
    assert!(app.hover_frame.opacity > 0.4 && app.hover_frame.opacity < 0.6);
    step(&mut app, 4.120, Vec::new(), true);
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    // 只有后续 Win32 WM_MOUSEMOVE 清除 pointer_left 后，才会重新开始停留计时。
    step(&mut app, 4.200, Vec::new(), false);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::DwellUntil(4_500)
    );

    let _ = std::fs::remove_dir_all(temp);
}
