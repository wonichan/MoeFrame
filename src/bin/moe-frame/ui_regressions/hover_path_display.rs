use super::harness::*;
use eframe::egui::{self, Context, Event, PointerButton, Pos2, Rect, Vec2};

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
    custom_app.frame_art = crate::FrameArtHost::Loaded {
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

    let hover_until_visible = |app: &mut crate::FrameApp, start_secs: f64, pos: Pos2| {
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
        Some(crate::NativeGesture::Move)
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

#[test]
fn hover_info_overlay_shows_file_size_and_falls_back_when_missing() {
    let (mut app, temp) = test_app("hover-info-size-and-fallback");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let folder = temp.join("library");
    let sized_image = folder.join("2025").join("夏").join("01.jpg");
    seed_showing_image_via_loaded_reply(&mut app, &ctx, &folder, &sized_image, Some(2_464_154));
    let expected = r"2025\夏\01.jpg · 2.35 MB";

    run_app_frame_at(
        &mut app,
        &ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut app, &ctx, 1.300, Vec::new());
    let visible = run_app_frame_at(&mut app, &ctx, 1.450, Vec::new());
    let minimal_image_rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(400.0, 300.0));
    let (_, text_rect, clip_rect) = find_painted_text_shape(&visible, |t| t == expected)
        .expect("minimal image_rect hover must paint path with size");
    assert_eq!(find_painted_text_alpha(&visible, expected), Some(255));
    assert!(
        minimal_image_rect.contains_rect(text_rect),
        "text_rect={text_rect:?} not inside {minimal_image_rect:?}"
    );
    assert_eq!(clip_rect, minimal_image_rect);
    assert_eq!(
        app.hover_frame.wakeup,
        moe_frame::hover_path::HoverWakeup::None
    );

    // 缺失文件字节数时静默降级为仅显示相对路径，无尾随分隔符或伪造体积。
    let (mut no_size_app, no_size_temp) = test_app("hover-info-missing-size");
    let no_size_ctx = Context::default();
    no_size_app.appearance = moe_frame::config::AppearanceMode::Minimal;
    no_size_app
        .core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let no_size_folder = no_size_temp.join("library");
    let no_size_image = no_size_folder.join("Albums").join("plain.png");
    seed_showing_image_via_loaded_reply(
        &mut no_size_app,
        &no_size_ctx,
        &no_size_folder,
        &no_size_image,
        None,
    );
    let fallback_expected = r"Albums\plain.png";
    run_app_frame_at(
        &mut no_size_app,
        &no_size_ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut no_size_app, &no_size_ctx, 1.300, Vec::new());
    let fallback_visible = run_app_frame_at(&mut no_size_app, &no_size_ctx, 1.450, Vec::new());
    let (_, fallback_rect, fallback_clip) =
        find_painted_text_shape(&fallback_visible, |t| t == fallback_expected)
            .expect("minimal image_rect hover must fall back to relative path");
    assert_eq!(
        find_painted_text_alpha(&fallback_visible, fallback_expected),
        Some(255)
    );
    assert!(
        minimal_image_rect.contains_rect(fallback_rect),
        "text_rect={fallback_rect:?} not inside {minimal_image_rect:?}"
    );
    assert_eq!(fallback_clip, minimal_image_rect);
    assert!(
        find_painted_text_shape(&fallback_visible, |t| t.contains(" · ")
            || t.contains("0 B"))
        .is_none()
    );

    let _ = std::fs::remove_dir_all(temp);
    let _ = std::fs::remove_dir_all(no_size_temp);
}

#[test]
fn hover_info_overlay_clips_inside_image_rect_for_builtin_and_custom_with_size() {
    // 1. 内置画框：400x300、框宽 14 + 卡纸宽 20 => image_rect = [34..366, 34..266]。
    let (mut builtin_app, builtin_temp) = test_app("hover-info-builtin-size");
    let builtin_ctx = Context::default();
    builtin_app.appearance = moe_frame::config::AppearanceMode::Builtin;
    builtin_app.frame = moe_frame::config::BuiltinFrame {
        preset: moe_frame::config::FramePreset::Walnut,
        frame_width: 14.0,
        mat_width: 20.0,
    };
    let b_folder = builtin_temp.join("library");
    let b_img = b_folder.join("Albums").join("01.jpg");
    seed_showing_image_via_loaded_reply(
        &mut builtin_app,
        &builtin_ctx,
        &b_folder,
        &b_img,
        Some(430_080),
    );
    let b_expected = r"Albums\01.jpg · 420 KB";

    // 停留在框体/卡纸边缘不触发。
    run_app_frame_at(
        &mut builtin_app,
        &builtin_ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(16.0, 150.0))],
    );
    let on_edge = run_app_frame_at(
        &mut builtin_app,
        &builtin_ctx,
        1.600,
        vec![Event::PointerMoved(Pos2::new(200.0, 285.0))],
    );
    assert_eq!(find_painted_text_alpha(&on_edge, b_expected), None);

    run_app_frame_at(
        &mut builtin_app,
        &builtin_ctx,
        2.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 150.0))],
    );
    run_app_frame_at(&mut builtin_app, &builtin_ctx, 2.300, Vec::new());
    let builtin_visible = run_app_frame_at(&mut builtin_app, &builtin_ctx, 2.450, Vec::new());
    let (_, text_rect, clip_rect) = find_painted_text_shape(&builtin_visible, |t| t == b_expected)
        .expect("builtin image_rect hover must paint path with size");
    let builtin_image_rect = Rect::from_min_max(Pos2::new(34.0, 34.0), Pos2::new(366.0, 266.0));
    assert!(
        builtin_image_rect.contains_rect(text_rect),
        "text_rect={text_rect:?} not inside {builtin_image_rect:?}"
    );
    assert_eq!(clip_rect, builtin_image_rect);
    let _ = std::fs::remove_dir_all(builtin_temp);

    // 2. 自定义相框图：400x300、内洞 [40..360, 30..230]。
    let (mut custom_app, custom_temp) = test_app("hover-info-custom-size");
    let custom_ctx = Context::default();
    custom_app.appearance = moe_frame::config::AppearanceMode::Custom;
    custom_app.frame_art = crate::FrameArtHost::Loaded {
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
    seed_showing_image_via_loaded_reply(
        &mut custom_app,
        &custom_ctx,
        &c_folder,
        &c_img,
        Some(1_342_177_280),
    );
    let c_expected = r"Custom\art.png · 1.25 GB";

    run_app_frame_at(
        &mut custom_app,
        &custom_ctx,
        1.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 265.0))],
    );
    let on_art_border = run_app_frame_at(&mut custom_app, &custom_ctx, 1.600, Vec::new());
    assert_eq!(find_painted_text_alpha(&on_art_border, c_expected), None);

    run_app_frame_at(
        &mut custom_app,
        &custom_ctx,
        2.000,
        vec![Event::PointerMoved(Pos2::new(200.0, 140.0))],
    );
    run_app_frame_at(&mut custom_app, &custom_ctx, 2.300, Vec::new());
    let custom_visible = run_app_frame_at(&mut custom_app, &custom_ctx, 2.450, Vec::new());
    let (_, text_rect, clip_rect) = find_painted_text_shape(&custom_visible, |t| t == c_expected)
        .expect("custom hole hover must paint path with size");
    let custom_image_rect = Rect::from_min_max(Pos2::new(40.0, 30.0), Pos2::new(360.0, 230.0));
    assert!(
        custom_image_rect.contains_rect(text_rect),
        "text_rect={text_rect:?} not inside {custom_image_rect:?}"
    );
    assert_eq!(clip_rect, custom_image_rect);
    let _ = std::fs::remove_dir_all(custom_temp);
}

fn measure_capsule_text_width(ctx: &Context, text: &str) -> f32 {
    let mut width = 0.0;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 200.0))),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let font = egui::FontId::proportional(13.5);
        width = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
            .size()
            .x;
    });
    output.textures_delta.clear();
    width
}

fn minimal_window_width_for_max_text(max_text_w: f32) -> f32 {
    let mut lo = 1.0_f32;
    let mut hi = (max_text_w + 128.0).max(200.0);
    for _ in 0..40 {
        let mid = (lo + hi) * 0.5;
        let actual = crate::frame_paint::BottomCapsuleLayout::for_rect(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(mid, 200.0),
        ))
        .max_text_w;
        if actual < max_text_w {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

#[test]
fn hover_info_overlay_three_tier_narrowing_and_tiny_skip_under_real_font() {
    let (mut app, temp) = test_app("hover-info-three-tier");
    let ctx = Context::default();
    app.appearance = moe_frame::config::AppearanceMode::Minimal;
    app.core
        .handle(moe_frame::app_core::Intent::PlayPauseToggled { now_ms: 0 });
    let folder = temp.join("library");
    let image = folder
        .join("2025")
        .join("VeryLongDirectoryName")
        .join("Artwork.png");
    seed_showing_image_via_loaded_reply(&mut app, &ctx, &folder, &image, Some(2_464_154));
    let full = r"2025\VeryLongDirectoryName\Artwork.png · 2.35 MB";
    let suffix = " · 2.35 MB";

    // 先跑一帧以初始化 egui 默认字体，并测量真实排版宽度。
    run_app_frame_sized_at(
        &mut app,
        &ctx,
        Vec2::new(500.0, 200.0),
        1.000,
        vec![Event::PointerMoved(Pos2::new(250.0, 100.0))],
    );
    let full_w = measure_capsule_text_width(&ctx, full);
    let dir_elided_w = measure_capsule_text_width(&ctx, r"…\Artwork.png · 2.35 MB");
    let mid_target_w = dir_elided_w + 2.0;
    let stem_elided_target_w = measure_capsule_text_width(&ctx, r"…\Ar…rk.png · 2.35 MB") + 1.0;
    let suffix_w = measure_capsule_text_width(&ctx, suffix);
    assert!(mid_target_w < full_w);
    assert!(stem_elided_target_w < dir_elided_w);

    // 1. 宽度充足：完整显示 <相对路径> · <大小>。
    let wide = Vec2::new(minimal_window_width_for_max_text(full_w + 4.0), 200.0);
    run_app_frame_sized_at(
        &mut app,
        &ctx,
        wide,
        1.300,
        vec![Event::PointerMoved(Pos2::new(wide.x * 0.5, 100.0))],
    );
    let wide_out = run_app_frame_sized_at(&mut app, &ctx, wide, 1.450, Vec::new());
    assert_eq!(find_painted_text_alpha(&wide_out, full), Some(255));

    // 2. 中度窄窗：保留右侧 ` · 2.35 MB`，向左省略前置目录。
    let medium = Vec2::new(minimal_window_width_for_max_text(mid_target_w), 200.0);
    let medium_out = run_app_frame_sized_at(
        &mut app,
        &ctx,
        medium,
        1.500,
        vec![Event::PointerMoved(Pos2::new(medium.x * 0.5, 100.0))],
    );
    let (med_text, med_rect, _) = find_painted_text_shape(&medium_out, |t| t.contains(suffix))
        .expect("medium narrow window must keep size suffix and elide path");
    assert!(med_text.starts_with("…\\"), "got {med_text}");
    assert!(med_text.ends_with(suffix), "got {med_text}");
    assert!(med_rect.width() <= medium.x, "overflow width: {med_rect:?}");
    assert!(
        med_rect.height() < 30.0,
        "must remain single line: {med_rect:?}"
    );

    // 2.5 更窄窗口：保留右侧 ` · 2.35 MB`，在带 `…\` 前缀下对文件名主名做中间省略。
    let stem_narrow = Vec2::new(
        minimal_window_width_for_max_text(stem_elided_target_w),
        200.0,
    );
    let stem_out = run_app_frame_sized_at(
        &mut app,
        &ctx,
        stem_narrow,
        1.550,
        vec![Event::PointerMoved(Pos2::new(stem_narrow.x * 0.5, 100.0))],
    );
    let (stem_text, stem_rect, _) = find_painted_text_shape(&stem_out, |t| t.contains(suffix))
        .expect("stem-elided narrow window must keep size suffix and middle-elide stem");
    assert!(stem_text.starts_with("…\\"), "got {stem_text}");
    assert!(stem_text.ends_with(".png · 2.35 MB"), "got {stem_text}");
    let elided_stem = stem_text
        .strip_prefix("…\\")
        .and_then(|s| s.strip_suffix(".png · 2.35 MB"))
        .expect("elided stem bounded by prefix and suffix");
    assert!(elided_stem.contains('…'), "got {stem_text}");
    assert!(
        elided_stem.chars().count() < "Artwork".chars().count(),
        "stem was not strictly shortened: got {stem_text}"
    );
    assert!(
        stem_rect.width() <= stem_narrow.x,
        "overflow width: {stem_rect:?}"
    );
    assert!(
        stem_rect.height() < 30.0,
        "must remain single line: {stem_rect:?}"
    );

    // 3. 极窄窗：保留后缀会让左侧路径退化为纯省略号或空串，舍弃大小后缀回退纯路径省略。
    let very_narrow = Vec2::new(minimal_window_width_for_max_text(suffix_w + 1.0), 200.0);
    let narrow_out = run_app_frame_sized_at(
        &mut app,
        &ctx,
        very_narrow,
        1.600,
        vec![Event::PointerMoved(Pos2::new(very_narrow.x * 0.5, 100.0))],
    );
    let (narrow_text, narrow_rect, _) =
        find_painted_text_shape(&narrow_out, |t| t.contains(".png") || t.contains('…'))
            .expect("very narrow window must fall back to elided path without size");
    assert!(
        !narrow_text.contains(" · "),
        "expected size suffix dropped, got {narrow_text}"
    );
    assert_ne!(narrow_text, "…");
    assert!(
        narrow_rect.width() <= very_narrow.x,
        "overflow width: {narrow_rect:?}"
    );

    // 4. 极端狭小窗口：安全跳过绘制。
    let tiny = Vec2::new(48.0, 32.0);
    let tiny_out = run_app_frame_sized_at(
        &mut app,
        &ctx,
        tiny,
        1.700,
        vec![Event::PointerMoved(Pos2::new(24.0, 16.0))],
    );
    assert!(
        find_painted_text_shape(&tiny_out, |t| t.contains(".png") || t.contains('…')).is_none(),
        "extreme tiny window must skip painting hover info capsule"
    );

    let _ = std::fs::remove_dir_all(temp);
}
