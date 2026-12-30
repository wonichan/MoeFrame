use super::harness::*;
use eframe::egui::{
    self, Color32, Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2,
};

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

    let hover_to_visible = |app: &mut crate::FrameApp, base_secs: f64| {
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
        Some(crate::NativeGesture::Move)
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
        Some(crate::NativeGesture::Resize)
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
        crate::frame_ui::next_frame_delay(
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
        crate::frame_ui::next_frame_delay(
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
    assert!(!crate::app::resolve_hover_inside_image(
        1,
        rect,
        Some(inside),
        true
    ));
    assert!(crate::app::resolve_hover_inside_image(
        1,
        rect,
        Some(inside),
        false
    ));
    assert!(!crate::app::resolve_hover_inside_image(
        1, rect, None, false
    ));
    // 无头测试（hwnd == 0）只看 egui hover_pos，忽略 Win32 离开标志。
    assert!(crate::app::resolve_hover_inside_image(
        0,
        rect,
        Some(inside),
        true
    ));

    // 真实上下文带残留 hover_pos（甚至同帧带有缓冲 Event::PointerMoved）驱动状态机，验证 Win32 离开标志驱动淡出归零。
    app.hwnd = 1;
    let step = |app: &mut crate::FrameApp, time_secs: f64, events: Vec<Event>, win32_left: bool| {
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

#[test]
fn hover_info_overlay_switches_path_and_size_atomically_across_transition_and_clears_on_empty() {
    let (mut app, temp) = test_app("hover-info-transition-size");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::AnimationSelected(
            moe_frame::config::Animation::Curl,
        ));
    let folder = temp.join("library");
    let first = folder.join("2025").join("first.jpg");
    let second = folder.join("2025").join("second.png");

    // 经真实 Reply::Loaded 载入首图（420 KB）。
    app.core
        .handle(moe_frame::app_core::Intent::FolderPicked(folder.clone()));
    app.core
        .handle(moe_frame::app_core::Intent::ScanCompleted(vec![
            first.clone(),
            second.clone(),
        ]));
    let seq = app
        .pipeline
        .begin_load(moe_frame::loading::DisplayMode::Fit, [400, 300]);
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let prev_rx = std::mem::replace(&mut app.reply_rx, reply_rx);
    reply_tx
        .send(crate::Reply::Loaded {
            seq,
            image: Some(test_display_image(&first, Some(430_080))),
        })
        .expect("reply channel open");
    app.drain_replies(&ctx);
    app.reply_rx = prev_rx;

    run_app_frame_at(
        &mut app,
        &ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut app, &ctx, 1.300, Vec::new());
    let visible = run_app_frame_at(&mut app, &ctx, 1.450, Vec::new());
    assert_eq!(
        find_painted_text_alpha(&visible, r"2025\first.jpg · 420 KB"),
        Some(255)
    );
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    // 1. 切换动画开始：通过 upload 传入新图（2.35 MB），浮层立即切为目标路径与新大小且保持全显。
    let nav_effects = app.core.handle(moe_frame::app_core::Intent::NextRequested);
    app.dispatch(&ctx, nav_effects);
    app.upload(&ctx, test_display_image(&second, Some(2_464_154)));
    let start_effects = app.core.handle(moe_frame::app_core::Intent::LoadCompleted {
        shown: Some(second.clone()),
        now_ms: 1_500,
    });
    app.dispatch(&ctx, start_effects);
    assert!(app.transition.is_some());

    let during = run_app_frame_at(&mut app, &ctx, 1.650, Vec::new());
    assert!(app.transition.is_some());
    assert_eq!(
        find_painted_text_alpha(&during, r"2025\second.png · 2.35 MB"),
        Some(255)
    );
    assert_eq!(
        find_painted_text_alpha(&during, r"2025\first.jpg · 420 KB"),
        None
    );

    // 2. 切换动画完成转正后：保持显示同一份新图路径与大小。
    let after = run_app_frame_at(&mut app, &ctx, 2.250, Vec::new());
    assert!(app.transition.is_none());
    assert_eq!(
        find_painted_text_alpha(&after, r"2025\second.png · 2.35 MB"),
        Some(255)
    );
    assert_eq!(app.texture_file_size, Some(2_464_154));
    assert_eq!(app.incoming_file_size, None);

    // 3. Effect::Scan 取消在飞加载时同步清空 incoming_file_size。
    app.upload(&ctx, test_display_image(&first, Some(999_999)));
    assert_eq!(app.incoming_file_size, Some(999_999));
    app.dispatch(
        &ctx,
        vec![moe_frame::app_core::Effect::Scan(folder.clone())],
    );
    assert!(app.incoming.is_none());
    assert_eq!(app.incoming_file_size, None);

    // 4. 淡出至全隐稳态返回 HoverWakeup::None，无唤醒。
    run_app_frame_at(&mut app, &ctx, 2.300, vec![Event::PointerGone]);
    let gone = run_app_frame_at(&mut app, &ctx, 2.450, Vec::new());
    assert_eq!(
        find_painted_text_alpha(&gone, r"2025\second.png · 2.35 MB"),
        None
    );
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    // 5. 移走最后图片进入空状态：清空双槽大小与浮层。
    app.apply_image_removed(&ctx, first);
    app.apply_image_removed(&ctx, second);
    assert_eq!(app.core.view(), moe_frame::app_core::View::Empty);
    assert_eq!(app.texture_file_size, None);
    assert_eq!(app.incoming_file_size, None);
    assert_eq!(app.hover_frame.opacity, 0.0);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    let _ = std::fs::remove_dir_all(temp);
}

#[test]
fn hover_info_overlay_updates_file_size_on_refresh_swap_and_clears_on_empty_scan() {
    let (mut app, temp) = test_app("hover-info-refresh-and-scan-empty");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let folder = temp.join("library");
    let image = folder.join("Albums").join("updated.png");
    seed_showing_image_via_loaded_reply(&mut app, &ctx, &folder, &image, Some(430_080));

    // 先在 400x300 悬停至全显（420 KB），校验全显稳态无唤醒。
    run_app_frame_at(
        &mut app,
        &ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut app, &ctx, 1.300, Vec::new());
    let before = run_app_frame_at(&mut app, &ctx, 1.450, Vec::new());
    assert_eq!(
        find_painted_text_alpha(&before, r"Albums\updated.png · 420 KB"),
        Some(255)
    );
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    // 改变尺寸并停稳超过 0.25s 触发显示数据刷新请求，再回送真实 Reply::Refreshed（1.50 MB）。
    let resized = Vec2::new(500.0, 300.0);
    run_app_frame_sized_at(&mut app, &ctx, resized, 2.000, Vec::new());
    run_app_frame_sized_at(&mut app, &ctx, resized, 2.300, Vec::new());

    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let prev_rx = std::mem::replace(&mut app.reply_rx, reply_rx);
    reply_tx
        .send(crate::Reply::Refreshed {
            image: Some(test_display_image(&image, Some(1_572_864))),
        })
        .expect("reply channel open");
    let swapped = run_app_frame_sized_at(&mut app, &ctx, resized, 2.350, Vec::new());
    assert_eq!(
        find_painted_text_alpha(&swapped, r"Albums\updated.png · 1.50 MB"),
        Some(255)
    );
    assert_eq!(
        find_painted_text_alpha(&swapped, r"Albums\updated.png · 420 KB"),
        None
    );
    assert_eq!(app.texture_file_size, Some(1_572_864));
    assert_eq!(app.incoming_file_size, None);

    // 重扫返回空图库：同步清空双槽字节数与悬停浮层。
    reply_tx
        .send(crate::Reply::ScanCompleted(Vec::new()))
        .expect("reply channel open");
    let empty_out = run_app_frame_sized_at(&mut app, &ctx, resized, 2.400, Vec::new());
    app.reply_rx = prev_rx;
    assert_eq!(app.core.view(), moe_frame::app_core::View::Empty);
    assert_eq!(app.texture_file_size, None);
    assert_eq!(app.incoming_file_size, None);
    assert_eq!(
        find_painted_text_alpha(&empty_out, r"Albums\updated.png · 1.50 MB"),
        None
    );
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    let _ = std::fs::remove_dir_all(temp);
}
