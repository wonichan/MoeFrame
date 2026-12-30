use eframe::egui::{
    self, CentralPanel, Color32, Context, Event, Frame, Modifiers, PointerButton, Pos2, RawInput,
    Rect, Vec2,
};

pub(super) fn frame(ctx: &Context, events: Vec<Event>) -> bool {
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

pub(super) fn test_app(test_id: &str) -> (crate::FrameApp, std::path::PathBuf) {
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
    let app = crate::FrameApp {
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
        autostart_store: crate::RegAutostartStore,
        appearance: host.appearance,
        window_snap: host.window_snap,
        dock: crate::EdgeDockRuntime::new(host.edge_dock, false),
        move_targets: host.move_targets.clone(),
        toast: None,
        snap_detach_available: false,
        snap_anchor: Vec::new(),
        solo_drag: false,
        instance_number: host.instance_number,
        global_sync,
        frame: host.frame,
        frame_art_path: host.frame_art.clone(),
        frame_art: crate::FrameArtHost::NotSelected,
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

pub(super) fn run_app_frame(
    app: &mut crate::FrameApp,
    ctx: &Context,
    events: Vec<Event>,
) -> egui::FullOutput {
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

pub(super) fn run_app_frame_at(
    app: &mut crate::FrameApp,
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

pub(super) fn pointer_button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

pub(super) fn painted_text_center(output: &egui::FullOutput, text: &str) -> Option<Pos2> {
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

pub(super) fn open_context_menu(app: &mut crate::FrameApp, ctx: &Context) -> egui::FullOutput {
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

pub(super) fn choose_menu_item(
    app: &mut crate::FrameApp,
    ctx: &Context,
    label: &str,
) -> egui::FullOutput {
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
pub(super) fn run_focus_frame(
    app: &mut crate::FrameApp,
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

pub(super) fn has_window_level_command(
    output: &egui::FullOutput,
    level: egui::WindowLevel,
) -> bool {
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::WindowLevel(level))
}

pub(super) fn has_geometry_command(output: &egui::FullOutput) -> bool {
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

pub(super) fn run_settings_frame(
    app: &mut crate::FrameApp,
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

pub(super) fn click_settings_text(
    app: &mut crate::FrameApp,
    ctx: &Context,
    label: &str,
) -> egui::FullOutput {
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

pub(super) fn test_display_image(
    path: &std::path::Path,
    file_size_bytes: Option<u64>,
) -> moe_frame::loading::DisplayImage {
    moe_frame::loading::DisplayImage {
        path: path.to_path_buf(),
        file_size_bytes,
        source_pixels: [4, 3],
        scaled_pixels: [1, 1],
        display_pixels: [1, 1],
        rgba: vec![255, 255, 255, 255],
    }
}

pub(super) fn seed_showing_image_via_loaded_reply(
    app: &mut crate::FrameApp,
    ctx: &Context,
    folder: &std::path::Path,
    image_path: &std::path::Path,
    file_size_bytes: Option<u64>,
) {
    seed_library_via_loaded_reply(app, ctx, folder, &[image_path], file_size_bytes);
}

pub(super) fn seed_two_image_library_via_loaded_reply(
    app: &mut crate::FrameApp,
    ctx: &Context,
    folder: &std::path::Path,
    first: &std::path::Path,
    second: &std::path::Path,
    first_file_size_bytes: Option<u64>,
) {
    seed_library_via_loaded_reply(app, ctx, folder, &[first, second], first_file_size_bytes);
}

fn seed_library_via_loaded_reply(
    app: &mut crate::FrameApp,
    ctx: &Context,
    folder: &std::path::Path,
    images: &[&std::path::Path],
    first_file_size_bytes: Option<u64>,
) {
    app.core.handle(moe_frame::app_core::Intent::FolderPicked(
        folder.to_path_buf(),
    ));
    app.core.handle(moe_frame::app_core::Intent::ScanCompleted(
        images.iter().map(|path| path.to_path_buf()).collect(),
    ));
    let seq = app
        .pipeline
        .begin_load(moe_frame::loading::DisplayMode::Fit, [400, 300]);
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let prev_rx = std::mem::replace(&mut app.reply_rx, reply_rx);
    reply_tx
        .send(crate::Reply::Loaded {
            seq,
            image: Some(test_display_image(images[0], first_file_size_bytes)),
        })
        .expect("reply channel open");
    app.drain_replies(ctx);
    app.reply_rx = prev_rx;
}

pub(super) fn seed_showing_image(
    app: &mut crate::FrameApp,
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
    app.texture = Some(crate::TextureSlot {
        handle: ctx.load_texture("test-image", image, egui::TextureOptions::LINEAR),
        file_size_bytes: None,
    });
}

pub(super) fn find_painted_text_alpha(output: &egui::FullOutput, text: &str) -> Option<u8> {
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

pub(super) fn run_app_frame_sized_at(
    app: &mut crate::FrameApp,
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

pub(super) fn find_painted_text_shape(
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

pub(super) fn seed_two_image_library(
    app: &mut crate::FrameApp,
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
    app.texture = Some(crate::TextureSlot {
        handle: ctx.load_texture("test-first", image, egui::TextureOptions::LINEAR),
        file_size_bytes: None,
    });
}

pub(super) fn run_unfocused_hover_frame_at(
    app: &mut crate::FrameApp,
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
