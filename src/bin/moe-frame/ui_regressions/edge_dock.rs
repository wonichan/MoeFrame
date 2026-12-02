use super::harness::*;
use eframe::egui::{self, Context, PointerButton, Pos2, RawInput, Rect, Vec2};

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
    app.native_gesture = Some(crate::NativeGesture::Resize);

    // 松手帧：frame_ui 顶部仍能见到 Resize 旗标推迟轮播，随后 update_window_geometry_with
    // 在构建观察前清掉 native_gesture 并立即产出宽高比锁定后的内尺寸请求。
    let outcome = crate::snap_subclass::ModalGestureOutcome {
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
            resizing_at_frame_top = app.native_gesture == Some(crate::NativeGesture::Resize);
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
    app.dock.pending_resize = Some(crate::PendingDockResize {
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
