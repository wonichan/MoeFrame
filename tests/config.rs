//! 工单 10：配置契约的真实文件测试（临时目录，不 mock 文件系统）。

mod common;

use moe_frame::{
    config::{
        append_move_target, move_target_path_eq, normalize_move_target_path, Animation,
        AppearanceMode, BuiltinFrame, ConfigStore, FramePreset, MoveTarget, PlaybackMode,
    },
    edge_dock::EdgeDock,
    window_geom::Insets,
};
use std::{fs, path::PathBuf};

fn temp_config(tag: &str) -> PathBuf {
    common::temp_root("moeframe-config-test", tag).join("config.toml")
}

#[test]
fn missing_file_yields_defaults_and_writes_back_a_legal_config() {
    let path = temp_config("missing");
    let mut store = ConfigStore::load(&path);
    let config = store.config().clone();
    assert_eq!(config.image_folder, None);
    assert!(config.recursive);
    assert_eq!(config.window.width, 480);
    assert_eq!(config.window.height, 320);
    assert_eq!(config.window.x, None);
    assert_eq!(config.playback.mode, PlaybackMode::Random);
    assert_eq!(config.playback.interval_secs, 30);
    assert!(config.playback.pause_on_hover);
    assert_eq!(config.playback.animation, Animation::Curl);
    assert!(!config.display.show_filename);
    assert!(!config.general.autostart);
    assert_eq!(config.resume.current_image, None);

    store.set_image_folder(Some("D:\\Pictures\\Anime")).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let reparsed = ConfigStore::load(&path);
    assert_eq!(
        reparsed.config().image_folder.as_deref(),
        Some("D:\\Pictures\\Anime")
    );
    // The P1 keys are written with defaults; animation defaults to curl
    // (切换动画专题工单 01 起它驱动核心转场，不再是只保存的占位）。
    assert!(text.contains("pause_on_hover = true"), "{text}");
    assert!(text.contains("animation = \"curl\""), "{text}");
    assert!(text.contains("show_filename = false"), "{text}");
}

#[test]
fn corrupt_file_falls_back_to_defaults_without_crashing() {
    let path = temp_config("corrupt");
    fs::write(&path, "this is = not [ valid toml").unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().playback.interval_secs, 30);
    assert_eq!(store.config().image_folder, None);
    // The repaired file on disk must be parseable again.
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.parse::<toml_edit::DocumentMut>().is_ok());
}

#[test]
fn bad_fields_are_repaired_individually_and_legal_ones_survive() {
    let path = temp_config("repair");
    fs::write(
        &path,
        r##"
image_folder = "E:\\图 库"
recursive = "yes"

[window]
x = 1200
y = 600
width = -5
height = 320
lock_aspect = true

[playback]
mode = "bogus"
interval_secs = 2
pause_on_hover = "yes"
animation = "spin"

[display]
fit_mode = "fill"
show_filename = true

[general]
autostart = true
current_image = "E:\\图 库\\a.png"
"##,
    )
    .unwrap();
    let store = ConfigStore::load(&path);
    let config = store.config();
    // Legal hand edits survive untouched.
    assert_eq!(config.image_folder.as_deref(), Some("E:\\图 库"));
    assert_eq!(config.window.x, Some(1200));
    assert_eq!(config.window.y, Some(600));
    assert!(config.display.show_filename);
    assert!(config.general.autostart);
    assert_eq!(
        config.resume.current_image.as_deref(),
        Some("E:\\图 库\\a.png")
    );
    // Illegal fields fall back per the contract.
    assert!(config.recursive, "non-bool recursive repairs to true");
    assert_eq!(config.window.width, 480, "non-positive width repairs");
    assert_eq!(config.playback.mode, PlaybackMode::Random);
    assert_eq!(config.playback.interval_secs, 3, "integer clamps to range");
    assert!(config.playback.pause_on_hover);
    assert_eq!(config.playback.animation, Animation::Curl);
    // Repairs are written back to disk.
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("interval_secs = 3"), "{text}");
    assert!(text.contains("mode = \"random\""), "{text}");
}

// ---------- 切换动画专题工单 01：animation 档位、迁移与保存 ----------

fn store_with_animation(tag: &str, stored: &str) -> (PathBuf, ConfigStore) {
    let path = temp_config(tag);
    fs::write(
        &path,
        format!(
            "[playback]\nmode = \"sequential\"\ninterval_secs = 30\nanimation = \"{stored}\"\n"
        ),
    )
    .unwrap();
    let store = ConfigStore::load(&path);
    (path, store)
}

#[test]
fn every_animation_value_round_trips_unchanged() {
    for (stored, expected) in [
        ("none", Animation::None),
        ("curl", Animation::Curl),
        ("blinds", Animation::Blinds),
        ("ink", Animation::Ink),
        ("card", Animation::Card),
        ("pixel", Animation::Pixel),
        ("fade", Animation::Fade),
        ("random", Animation::Random),
    ] {
        let (path, store) = store_with_animation(&format!("anim-{stored}"), stored);
        assert_eq!(store.config().playback.animation, expected, "{stored}");
        // 合法值不触发修复写回：盘上的值原样保留。
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains(&format!("animation = \"{stored}\"")),
            "{stored}: {text}"
        );
    }
}

#[test]
fn legacy_and_unknown_animation_values_migrate_to_curl() {
    // none 是新旧共有的值，保留为无动画；slide 与未知值统一落默认卷页。
    let (_path, store) = store_with_animation("anim-keep-none", "none");
    assert_eq!(store.config().playback.animation, Animation::None);
    // fade 在对方两档时代是真实行为（交叉淡化），2026-11-23 收编后
    // 映射到新 Fade 档并保留，不再落卷页（收编工单 05）。
    let (path, store) = store_with_animation("anim-keep-fade", "fade");
    assert_eq!(store.config().playback.animation, Animation::Fade);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("animation = \"fade\""), "fade: {text}");
    for stored in ["slide", "spin"] {
        let (path, store) = store_with_animation(&format!("anim-migrate-{stored}"), stored);
        assert_eq!(
            store.config().playback.animation,
            Animation::Curl,
            "{stored}"
        );
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("animation = \"curl\""), "{stored}: {text}");
    }
}

#[test]
fn set_animation_writes_only_the_animation_key() {
    let (path, mut store) = store_with_animation("anim-set", "curl");
    store.set_animation(Animation::Ink).unwrap();
    assert_eq!(store.config().playback.animation, Animation::Ink);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("animation = \"ink\""), "{text}");
    assert!(text.contains("mode = \"sequential\""), "{text}");
    let reloaded = ConfigStore::load(&path);
    assert_eq!(reloaded.config().playback.animation, Animation::Ink);
}

#[test]
fn legacy_fit_and_aspect_lock_keys_are_removed_on_load() {
    let path = temp_config("legacy-display-settings");
    fs::write(
        &path,
        r#"
recursive = true
my_custom_note = "keep me"

[window]
width = 640
height = 400
lock_aspect = true

[playback]
mode = "random"
interval_secs = 30
pause_on_hover = true
animation = "slide"

[display]
fit_mode = "fill"
show_filename = false

[general]
autostart = false
"#,
    )
    .unwrap();

    let store = ConfigStore::load(&path);
    assert_eq!(store.config().window.width, 640);
    assert_eq!(store.config().window.height, 400);
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("lock_aspect"), "{text}");
    assert!(!text.contains("fit_mode"), "{text}");
    assert!(text.contains("my_custom_note = \"keep me\""), "{text}");
}

#[test]
fn decimal_interval_falls_back_to_30_not_clamped() {
    let path = temp_config("decimal-interval");
    fs::write(&path, "[playback]\ninterval_secs = 2.5\n").unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().playback.interval_secs, 30);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("interval_secs = 30"), "{text}");
}

#[test]
fn unrelated_save_preserves_legal_hand_edits_and_unknown_keys() {
    let path = temp_config("preserve");
    fs::write(
        &path,
        r##"
image_folder = "D:\\old"
my_custom_note = "keep me"

[playback]
interval_secs = 45

[display]
fit_mode = "fill"
"##,
    )
    .unwrap();
    let mut store = ConfigStore::load(&path);
    store.set_image_folder(Some("D:\\new folder")).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("interval_secs = 45"), "{text}");
    assert!(!text.contains("fit_mode"), "{text}");
    assert!(text.contains("my_custom_note = \"keep me\""), "{text}");
    let reloaded = ConfigStore::load(&path);
    assert_eq!(
        reloaded.config().image_folder.as_deref(),
        Some("D:\\new folder")
    );
    assert_eq!(reloaded.config().playback.interval_secs, 45);
}

#[test]
fn special_character_folder_path_round_trips() {
    let path = temp_config("special-chars");
    let mut store = ConfigStore::load(&path);
    let folder = "D:\\我的 图库 [test] & 收藏";
    store.set_image_folder(Some(folder)).unwrap();
    let reloaded = ConfigStore::load(&path);
    assert_eq!(reloaded.config().image_folder.as_deref(), Some(folder));
}

#[test]
fn saving_the_interval_changes_only_that_field() {
    let path = temp_config("interval-save");
    let mut store = ConfigStore::load(&path);
    store.set_image_folder(Some("D:\\图库")).unwrap();
    store.set_interval_secs(600).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("interval_secs = 600"), "{text}");
    assert!(text.contains("mode = \"random\""), "{text}");
    let reloaded = ConfigStore::load(&path);
    assert_eq!(reloaded.config().playback.interval_secs, 600);
    assert_eq!(reloaded.config().image_folder.as_deref(), Some("D:\\图库"));
    assert_eq!(reloaded.config().window.width, 480);
}

#[test]
fn saving_the_playback_mode_changes_only_that_field() {
    let path = temp_config("mode-save");
    let mut store = ConfigStore::load(&path);
    assert_eq!(store.config().playback.mode, PlaybackMode::Random);
    store.set_playback_mode(PlaybackMode::Sequential).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("mode = \"sequential\""), "{text}");
    assert!(text.contains("interval_secs = 30"), "{text}");
    let reloaded = ConfigStore::load(&path);
    assert_eq!(reloaded.config().playback.mode, PlaybackMode::Sequential);
    assert_eq!(reloaded.config().playback.interval_secs, 30);
}

#[test]
fn saving_the_animation_changes_only_that_field() {
    let path = temp_config("animation-save");
    let mut store = ConfigStore::load(&path);
    // 默认模板无 animation 键，默认档为卷页（对方 Slide 档已撤除）。
    assert_eq!(store.config().playback.animation, Animation::Curl);
    store.set_animation(Animation::None).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("animation = \"none\""), "{text}");
    assert!(text.contains("interval_secs = 30"), "{text}");
    let reloaded = ConfigStore::load(&path);
    assert_eq!(reloaded.config().playback.animation, Animation::None);
    assert_eq!(reloaded.config().playback.interval_secs, 30);
}

#[test]
fn resume_state_round_trips_across_two_loads() {
    let path = temp_config("resume-round-trip");
    let seen = vec!["D:\\图库\\a.png".to_string(), "D:\\图库\\b.png".to_string()];
    let history = vec!["D:\\图库\\a.png".to_string(), "D:\\图库\\b.png".to_string()];
    {
        let mut store = ConfigStore::load(&path);
        store
            .save_resume_state(Some("D:\\图库\\b.png"), &seen, &history)
            .unwrap();
    }
    // 第二次启动：三份状态原样读回，其他偏好不受影响。
    let store = ConfigStore::load(&path);
    assert_eq!(
        store.config().resume.current_image.as_deref(),
        Some("D:\\图库\\b.png")
    );
    assert_eq!(store.config().resume.round_seen, seen);
    assert_eq!(store.config().resume.history, history);
    assert_eq!(store.config().playback.interval_secs, 30);
}

#[test]
fn a_corrupt_resume_field_is_dropped_without_touching_the_others() {
    let path = temp_config("resume-field-repair");
    let text = "[general]\ncurrent_image = \"D:\\\\图库\\\\b.png\"\nround_seen = \"不是数组\"\nhistory = [\"D:\\\\图库\\\\a.png\", 42]\n";
    fs::write(&path, text).unwrap();
    let store = ConfigStore::load(&path);
    // round_seen 不是数组、history 混入非字符串：各自丢弃；current_image 合法保留并迁移到 1 号实例段。
    assert_eq!(
        store.config().resume.current_image.as_deref(),
        Some("D:\\图库\\b.png")
    );
    assert!(store.config().resume.round_seen.is_empty());
    assert!(store.config().resume.history.is_empty());
    let rewritten = fs::read_to_string(&path).unwrap();
    assert!(!rewritten.contains("round_seen"), "{rewritten}");
    assert!(!rewritten.contains("42"), "{rewritten}");
}

#[test]
fn an_overlong_saved_history_is_trimmed_to_the_newest_512() {
    let path = temp_config("resume-history-trim");
    let entries: Vec<String> = (0..600).map(|i| format!("D:\\图库\\{i}.png")).collect();
    let array = entries
        .iter()
        .map(|e| format!("\"{}\"", e.replace('\\', "\\\\")))
        .collect::<Vec<_>>()
        .join(", ");
    fs::write(&path, format!("[general]\nhistory = [{array}]\n")).unwrap();
    let store = ConfigStore::load(&path);
    let history = &store.config().resume.history;
    assert_eq!(history.len(), 512);
    assert_eq!(history.first().unwrap(), "D:\\图库\\88.png");
    assert_eq!(history.last().unwrap(), "D:\\图库\\599.png");
}

#[test]
fn interval_draft_parsing_keeps_the_two_rule_sets_apart() {
    use moe_frame::config::parse_interval_draft;
    // 区间内原样，越界钳制（与读配置的钳制方向一致）。
    assert_eq!(parse_interval_draft("30"), Some(30));
    assert_eq!(parse_interval_draft("3"), Some(3));
    assert_eq!(parse_interval_draft("2"), Some(3));
    assert_eq!(parse_interval_draft("0"), Some(3));
    assert_eq!(parse_interval_draft("-5"), Some(3));
    assert_eq!(parse_interval_draft("99999999"), Some(99_999_999));
    assert_eq!(parse_interval_draft("100000000"), Some(99_999_999));
    assert_eq!(parse_interval_draft("+42"), Some(42));
    // 超 i64 位数的纯数字仍是整数，按符号钳制，不当解析失败。
    assert_eq!(
        parse_interval_draft("99999999999999999999999999"),
        Some(99_999_999)
    );
    assert_eq!(parse_interval_draft("-99999999999999999999999999"), Some(3));
    // 解析失败一律 None：调用方保留上次有效值，绝不回退默认 30。
    assert_eq!(parse_interval_draft(""), None);
    assert_eq!(parse_interval_draft("3.5"), None);
    assert_eq!(parse_interval_draft("30.0"), None);
    assert_eq!(parse_interval_draft("abc"), None);
    assert_eq!(parse_interval_draft("1e3"), None);
    assert_eq!(parse_interval_draft("4 2"), None);
    assert_eq!(parse_interval_draft("-"), None);
}

#[test]
fn window_geometry_round_trips_through_a_real_file() {
    let path = temp_config("window-geom");
    let mut store = ConfigStore::load(&path);
    store
        .set_window_geometry(Some(1500), Some(700), 640, 400)
        .unwrap();
    let reparsed = ConfigStore::load(&path);
    assert_eq!(reparsed.config().window.x, Some(1500));
    assert_eq!(reparsed.config().window.y, Some(700));
    assert_eq!(reparsed.config().window.width, 640);
    assert_eq!(reparsed.config().window.height, 400);
    assert_eq!(reparsed.config().playback.interval_secs, 30);
    store.set_window_geometry(None, None, 480, 320).unwrap();
    let reparsed = ConfigStore::load(&path);
    assert_eq!(reparsed.config().window.x, None);
    assert_eq!(reparsed.config().window.y, None);
    assert_eq!(reparsed.config().window.width, 480);
}

#[test]
fn corrupt_window_fields_are_repaired_without_touching_other_sections() {
    let path = temp_config("window-repair");
    std::fs::write(
        &path,
        "image_folder = \"D:\\\\图库\"\n\n[window]\nx = \"东\"\ny = 40\nwidth = -5\nheight = 0\n",
    )
    .unwrap();
    let store = ConfigStore::load(&path);
    let window = &store.config().window;
    assert_eq!(window.x, None);
    assert_eq!(window.y, Some(40));
    assert_eq!(window.width, 480);
    assert_eq!(window.height, 320);
    assert_eq!(store.config().image_folder.as_deref(), Some("D:\\图库"));
}

// ---------- 外观模式（V2 相框外观专题工单 01） ----------

#[test]
fn appearance_defaults_to_builtin_and_is_written_back() {
    let path = temp_config("appearance-default");
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().display.appearance, AppearanceMode::Builtin);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("appearance = \"builtin\""), "{text}");
}

#[test]
fn appearance_parses_all_three_modes() {
    for (raw, expected) in [
        ("minimal", AppearanceMode::Minimal),
        ("builtin", AppearanceMode::Builtin),
        ("custom", AppearanceMode::Custom),
    ] {
        let path = temp_config(&format!("appearance-{raw}"));
        fs::write(
            &path,
            format!("[display]\nshow_filename = false\nappearance = \"{raw}\"\n"),
        )
        .unwrap();
        let store = ConfigStore::load(&path);
        assert_eq!(store.config().display.appearance, expected, "{raw}");
    }
}

#[test]
fn an_invalid_appearance_repairs_to_builtin() {
    let path = temp_config("appearance-invalid");
    fs::write(
        &path,
        "[display]\nshow_filename = true\nappearance = \"neon\"\n",
    )
    .unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().display.appearance, AppearanceMode::Builtin);
    // 修复写回磁盘，同表其他字段不动。
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("appearance = \"builtin\""), "{text}");
    assert!(text.contains("show_filename = true"), "{text}");
}

#[test]
fn set_appearance_mode_round_trips_and_preserves_other_keys() {
    let path = temp_config("appearance-set");
    let mut store = ConfigStore::load(&path);
    store.set_appearance_mode(AppearanceMode::Custom).unwrap();
    let reparsed = ConfigStore::load(&path);
    assert_eq!(reparsed.config().display.appearance, AppearanceMode::Custom);
    assert_eq!(reparsed.config().playback.interval_secs, 30);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("appearance = \"custom\""), "{text}");
}

// ---------- 内置画框参数（V2 相框外观专题工单 02） ----------

#[test]
fn builtin_frame_defaults_to_walnut_and_spec_widths_and_writes_back() {
    let path = temp_config("frame-default");
    let store = ConfigStore::load(&path);
    let frame = store.config().display.frame;
    assert_eq!(frame.preset, FramePreset::Walnut);
    assert_eq!(frame.frame_width, 14.0);
    assert_eq!(frame.mat_width, 18.0);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("frame_preset = \"walnut\""), "{text}");
    assert!(text.contains("frame_width = 14.0"), "{text}");
    assert!(text.contains("mat_width = 18.0"), "{text}");
}

#[test]
fn frame_preset_parses_all_four_and_invalid_repairs_to_walnut() {
    for (raw, expected) in [
        ("walnut", FramePreset::Walnut),
        ("oak", FramePreset::Oak),
        ("black", FramePreset::Black),
        ("white", FramePreset::White),
    ] {
        let path = temp_config(&format!("frame-preset-{raw}"));
        fs::write(&path, format!("[display]\nframe_preset = \"{raw}\"\n")).unwrap();
        let store = ConfigStore::load(&path);
        assert_eq!(store.config().display.frame.preset, expected, "{raw}");
    }
    let path = temp_config("frame-preset-invalid");
    fs::write(&path, "[display]\nframe_preset = \"marble\"\n").unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().display.frame.preset, FramePreset::Walnut);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("frame_preset = \"walnut\""), "{text}");
}

#[test]
fn frame_widths_clamp_to_the_slider_range_and_accept_integers() {
    let path = temp_config("frame-width-clamp");
    fs::write(&path, "[display]\nframe_width = 99\nmat_width = -5.0\n").unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().display.frame.frame_width, 40.0);
    assert_eq!(store.config().display.frame.mat_width, 0.0);
    // 钳制结果写回磁盘。
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("frame_width = 40.0"), "{text}");
    assert!(text.contains("mat_width = 0.0"), "{text}");
}

#[test]
fn invalid_frame_widths_repair_to_defaults() {
    let path = temp_config("frame-width-invalid");
    fs::write(&path, "[display]\nframe_width = \"wide\"\n").unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().display.frame.frame_width, 14.0);
    assert_eq!(store.config().display.frame.mat_width, 18.0);
}

#[test]
fn set_builtin_frame_round_trips_and_preserves_other_keys() {
    let path = temp_config("frame-set");
    let mut store = ConfigStore::load(&path);
    store
        .set_builtin_frame(BuiltinFrame {
            preset: FramePreset::Black,
            frame_width: 22.0,
            mat_width: 0.0,
        })
        .unwrap();
    let reparsed = ConfigStore::load(&path);
    assert_eq!(
        reparsed.config().display.frame,
        BuiltinFrame {
            preset: FramePreset::Black,
            frame_width: 22.0,
            mat_width: 0.0,
        }
    );
    assert_eq!(
        reparsed.config().display.appearance,
        AppearanceMode::Builtin
    );
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("frame_preset = \"black\""), "{text}");
}

#[test]
fn builtin_insets_equal_frame_plus_mat_on_every_side() {
    // 内置模式的单边内距 = 框宽 + 卡纸宽（工单 01 占位在此替换）；
    // 极简恒全 0；自定义仍全 0 占位（内距由工单 03 的分析结果供给）。
    let frame = BuiltinFrame {
        preset: FramePreset::Oak,
        frame_width: 14.0,
        mat_width: 18.0,
    };
    assert_eq!(
        AppearanceMode::Builtin.insets(frame),
        Insets {
            left: 32.0,
            top: 32.0,
            right: 32.0,
            bottom: 32.0,
        }
    );
    assert_eq!(AppearanceMode::Minimal.insets(frame), Insets::ZERO);
    assert_eq!(AppearanceMode::Custom.insets(frame), Insets::ZERO);
}

#[test]
fn autostart_mirror_round_trips_through_a_real_file() {
    let path = temp_config("autostart");
    let mut store = ConfigStore::load(&path);
    assert!(!store.config().general.autostart);
    store.set_autostart(true).unwrap();
    let reparsed = ConfigStore::load(&path);
    assert!(reparsed.config().general.autostart);
    assert_eq!(reparsed.config().playback.interval_secs, 30);
}

// ---------- 相框图路径（V2 相框外观专题工单 03） ----------

#[test]
fn frame_art_path_defaults_to_none_without_writing_the_key() {
    let path = temp_config("frame-art-default");
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().display.frame_art, None);
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("frame_art"), "{text}");
}

#[test]
fn set_frame_art_path_round_trips_and_clears() {
    let path = temp_config("frame-art-set");
    let mut store = ConfigStore::load(&path);
    store.set_frame_art_path(Some(r"D:\Art\frame.png")).unwrap();
    let reparsed = ConfigStore::load(&path);
    assert_eq!(
        reparsed.config().display.frame_art.as_deref(),
        Some(r"D:\Art\frame.png")
    );
    // 只动这一个键：同表 appearance 与其他表原样保留。
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("appearance = \"builtin\""), "{text}");
    assert_eq!(reparsed.config().playback.interval_secs, 30);

    store.set_frame_art_path(None).unwrap();
    let reparsed = ConfigStore::load(&path);
    assert_eq!(reparsed.config().display.frame_art, None);
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("frame_art"), "{text}");
}

#[test]
fn a_non_string_frame_art_path_is_repaired_to_none() {
    let path = temp_config("frame-art-invalid");
    fs::write(&path, "[display]\nshow_filename = true\nframe_art = 42\n").unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().display.frame_art, None);
    // 坏键被移除，同表其他字段不动。
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("frame_art"), "{text}");
    assert!(text.contains("show_filename = true"), "{text}");
}

// ---------- 多实例吸附专题工单 01：实例段、迁移与写入纪律 ----------

fn instance_sections(text: &str) -> usize {
    text.matches("[[instances]]").count()
}

#[test]
fn legacy_config_migrates_into_instance_one_exactly_once() {
    let path = temp_config("migrate-once");
    fs::write(
        &path,
        "image_folder = \"D:\\\\图库\"\nrecursive = true\n\n[window]\nx = 300\ny = 200\nwidth = 640\nheight = 400\n",
    )
    .unwrap();
    let store = ConfigStore::load_for_instance(&path, 1);
    assert_eq!(store.config().image_folder.as_deref(), Some("D:\\图库"));
    assert_eq!(
        (
            store.config().window.x,
            store.config().window.y,
            store.config().window.width,
            store.config().window.height
        ),
        (Some(300), Some(200), 640, 400),
        "1 号继承老配置的位置与图库"
    );
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(instance_sections(&text), 1, "迁移生成一段：{text}");
    // 重复启动不重复迁移、不丢数据。
    let store = ConfigStore::load_for_instance(&path, 1);
    assert_eq!(store.config().image_folder.as_deref(), Some("D:\\图库"));
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(instance_sections(&text), 1, "只迁移一次：{text}");
    // 默认 load 即 1 号，行为一致。
    let store = ConfigStore::load(&path);
    assert_eq!(store.config().instance_number, 1);
    assert_eq!(store.config().window.x, Some(300));
}

#[test]
fn a_second_instance_does_not_inherit_instance_ones_folder_or_geometry() {
    let path = temp_config("migrate-second");
    fs::write(
        &path,
        "image_folder = \"D:\\\\图库\"\n\n[window]\nx = 300\ny = 200\nwidth = 640\nheight = 400\n",
    )
    .unwrap();
    let store = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(store.config().instance_number, 2);
    assert_eq!(store.config().image_folder, None);
    assert_eq!(store.config().window.x, None);
    assert_eq!(store.config().window.width, 480);
    // 迁移出的一号段仍在，数值不被二号的出现改动。
    let first = ConfigStore::load_for_instance(&path, 1);
    assert_eq!(first.config().image_folder.as_deref(), Some("D:\\图库"));
    assert_eq!(first.config().window.x, Some(300));
    assert_eq!(first.config().instances.len(), 2);
}

#[test]
fn interleaved_writes_from_two_instances_keep_both_changes() {
    let path = temp_config("interleave");
    let mut a = ConfigStore::load_for_instance(&path, 1);
    let mut b = ConfigStore::load_for_instance(&path, 2);
    // 交错写回：A 改图库、B 改几何、A 再改全局间隔、B 再改图库。
    // 旧的整文件覆写口径下，后写者会凭内存副本回滚先写者的改动。
    a.set_image_folder(Some("D:\\A 图库")).unwrap();
    b.set_window_geometry(Some(700), Some(500), 640, 400)
        .unwrap();
    a.set_interval_secs(99).unwrap();
    b.set_image_folder(Some("D:\\B 图库")).unwrap();
    a.set_window_geometry(Some(10), Some(20), 480, 320).unwrap();

    let a = ConfigStore::load_for_instance(&path, 1);
    assert_eq!(a.config().image_folder.as_deref(), Some("D:\\A 图库"));
    assert_eq!(
        (a.config().window.x, a.config().window.y),
        (Some(10), Some(20))
    );
    assert_eq!(a.config().playback.interval_secs, 99, "全局改动不被回滚");
    let b = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(b.config().image_folder.as_deref(), Some("D:\\B 图库"));
    assert_eq!(
        (
            b.config().window.x,
            b.config().window.y,
            b.config().window.width,
            b.config().window.height
        ),
        (Some(700), Some(500), 640, 400),
        "B 的几何不被 A 的写回回滚"
    );
    assert_eq!(b.config().playback.interval_secs, 99);
}

#[test]
fn writing_my_section_never_changes_the_other_instances_fields() {
    let path = temp_config("section-isolation");
    {
        let mut b = ConfigStore::load_for_instance(&path, 2);
        b.set_image_folder(Some("D:\\B 图库")).unwrap();
        b.set_window_geometry(Some(700), Some(500), 640, 400)
            .unwrap();
    }
    let before = ConfigStore::load_for_instance(&path, 2)
        .config()
        .instances
        .clone();
    let mut a = ConfigStore::load_for_instance(&path, 1);
    a.set_image_folder(Some("D:\\A 图库")).unwrap();
    a.set_window_geometry(Some(1), Some(2), 800, 600).unwrap();
    a.set_interval_secs(45).unwrap();
    let after = ConfigStore::load_for_instance(&path, 1)
        .config()
        .instances
        .clone();
    let b_before = before.iter().find(|i| i.number == 2).unwrap();
    let b_after = after.iter().find(|i| i.number == 2).unwrap();
    assert_eq!(b_before, b_after, "A 的写回不得改 B 段的任何字段");
}

#[test]
fn load_repair_write_back_preserves_other_instances_current_data() {
    // 审查修复 S2：load 的修复写回改走 update 唯一通道（重读磁盘
    // 当前文档再重跑修复），不再凭首次读入的文档整表覆写。本测
    // 构造「盘上已有 B 的最新数据、且文件带一处待修复字段」的
    // 状态，A 的 load 修复写回后 B 的图库与几何必须原样保留。
    let path = temp_config("load-repair-channel");
    {
        let mut b = ConfigStore::load_for_instance(&path, 2);
        b.set_image_folder(Some("D:\\B 图库")).unwrap();
        b.set_window_geometry(Some(700), Some(500), 640, 400)
            .unwrap();
        b.set_interval_secs(30).unwrap();
    }
    // 在盘上文本里把间隔改成非法值，制造一处与实例段无关的修复点。
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("interval_secs = 30"), "{text}");
    fs::write(
        &path,
        text.replace("interval_secs = 30", "interval_secs = \"bad\""),
    )
    .unwrap();

    let a = ConfigStore::load_for_instance(&path, 1);
    assert_eq!(a.config().playback.interval_secs, 30, "非法间隔被修复");

    let b = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(b.config().image_folder.as_deref(), Some("D:\\B 图库"));
    assert_eq!(
        (
            b.config().window.x,
            b.config().window.y,
            b.config().window.width,
            b.config().window.height
        ),
        (Some(700), Some(500), 640, 400),
        "A 的 load 修复写回不得回滚 B 的实例段"
    );
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("interval_secs = 30"), "{text}");
}

// ---------- 窗口吸附开关（多实例吸附专题工单 02） ----------

#[test]
fn window_snap_defaults_on_and_round_trips() {
    let path = temp_config("window-snap");
    let mut store = ConfigStore::load(&path);
    assert!(store.config().general.window_snap, "默认开");
    store.set_window_snap(false).unwrap();
    let reparsed = ConfigStore::load(&path);
    assert!(!reparsed.config().general.window_snap);
    // 只动 general.window_snap 一个键：其余全局字段原样。
    assert_eq!(reparsed.config().playback.interval_secs, 30);
    assert!(!reparsed.config().general.autostart);
}

#[test]
fn window_snap_bad_value_repairs_to_default_on() {
    let path = temp_config("window-snap-repair");
    fs::write(&path, "[general]\nwindow_snap = \"yes\"\n").unwrap();
    let store = ConfigStore::load(&path);
    assert!(store.config().general.window_snap, "非法值修复回默认开");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("window_snap = true"), "{text}");
}

// ---------- 在运行标记（多实例吸附专题工单 04） ----------

#[test]
fn running_marker_round_trips_on_the_own_section_only() {
    let path = temp_config("running-marker");
    let mut a = ConfigStore::load_for_instance(&path, 1);
    let mut b = ConfigStore::load_for_instance(&path, 2);
    let marker = |store: &ConfigStore, number: u32| {
        store
            .config()
            .instances
            .iter()
            .find(|i| i.number == number)
            .map(|i| i.running)
    };
    assert_eq!(marker(&a, 1), Some(false), "默认不在运行");
    a.set_instance_running(true).unwrap();
    b.set_instance_running(true).unwrap();
    let fresh_a = ConfigStore::load_for_instance(&path, 1);
    assert_eq!(marker(&fresh_a, 1), Some(true));
    assert_eq!(marker(&fresh_a, 2), Some(true), "A 的置位不改 B 的标记");
    // 正常退出清除自己的标记，对方的残留标记原样保留（崩溃残留口径）。
    a.set_instance_running(false).unwrap();
    let fresh_b = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(marker(&fresh_b, 1), Some(false));
    assert_eq!(marker(&fresh_b, 2), Some(true));
}

// ---------- 常用移动目录（图片整理专题工单 02） ----------

#[test]
fn move_targets_default_empty_and_legacy_config_without_section_is_not_rewritten() {
    let path = temp_config("move-targets-default");
    let store = ConfigStore::load(&path);
    assert!(store.config().move_targets.is_empty());
    let bytes_before = fs::read(&path).unwrap();
    assert!(
        !String::from_utf8_lossy(&bytes_before).contains("move_targets"),
        "默认无常用目录时不写空段"
    );

    // 再次加载无 move_targets 段的合法配置：不触发修复写回。
    let reloaded = ConfigStore::load(&path);
    assert!(reloaded.config().move_targets.is_empty());
    assert_eq!(fs::read(&path).unwrap(), bytes_before);
}

#[test]
fn move_targets_round_trip_and_clearing_removes_section_cleanly() {
    let path = temp_config("move-targets-roundtrip");
    let mut store = ConfigStore::load(&path);
    let targets = vec![
        MoveTarget {
            path: r"D:\收藏\精选 [1]".to_owned(),
            alias: Some("精选".to_owned()),
        },
        MoveTarget {
            path: r"E:\Archive\2026".to_owned(),
            alias: None,
        },
    ];
    store.set_move_targets(&targets).unwrap();
    assert_eq!(store.config().move_targets, targets);

    let reloaded = ConfigStore::load(&path);
    assert_eq!(reloaded.config().move_targets, targets);
    assert_eq!(reloaded.config().playback.interval_secs, 30);

    // 清空后移出键并保持文件整洁可重读。
    store.set_move_targets(&[]).unwrap();
    assert!(store.config().move_targets.is_empty());
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("move_targets"), "{text}");
    let reloaded = ConfigStore::load(&path);
    assert!(reloaded.config().move_targets.is_empty());
}

#[test]
fn move_targets_repair_bad_items_aliases_and_case_insensitive_duplicates() {
    let path = temp_config("move-targets-repair");
    fs::write(
        &path,
        r#"
my_note = "keep"

[[move_targets]]
path = "  D:\\Fav\\Anime  "
alias = "  动漫  "
extra_field = "keep-entry-unknown"

[[move_targets]]
alias = "缺路径"

[[move_targets]]
path = "   "
alias = "纯空白路径"

[[move_targets]]
path = 42

[[move_targets]]
path = "d:/fav/anime/"
alias = "重复大小写斜杠"

[[move_targets]]
path = "\\\\?\\D:\\FAV\\ANIME\\\\"
alias = "重复长路径前缀"

[[move_targets]]
path = "E:\\Photos\\"
alias = "   "

[[move_targets]]
path = "F:\\Wallpapers"
alias = 999
"#,
    )
    .unwrap();

    let store = ConfigStore::load(&path);
    assert_eq!(
        store.config().move_targets,
        vec![
            MoveTarget {
                path: r"D:\Fav\Anime".to_owned(),
                alias: Some("动漫".to_owned()),
            },
            MoveTarget {
                path: r"E:\Photos\".to_owned(),
                alias: None,
            },
            MoveTarget {
                path: r"F:\Wallpapers".to_owned(),
                alias: None,
            },
        ]
    );
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("my_note = \"keep\""), "{text}");
    assert!(
        text.contains("extra_field = \"keep-entry-unknown\""),
        "{text}"
    );
    assert!(!text.contains("重复大小写斜杠"), "{text}");
    assert!(!text.contains("缺路径"), "{text}");
    assert!(!text.contains("999"), "{text}");

    // 修复结果已落盘，二次加载不再改文件。
    let bytes_after_repair = fs::read(&path).unwrap();
    let reloaded = ConfigStore::load(&path);
    assert_eq!(reloaded.config().move_targets, store.config().move_targets);
    assert_eq!(fs::read(&path).unwrap(), bytes_after_repair);
}

#[test]
fn move_targets_repair_non_table_items_and_invalid_section_types() {
    // 混合非表项的内联数组：丢弃非表项与重复项，保留合法项并写回规范表数组。
    let path = temp_config("move-targets-inline-mixed");
    fs::write(
        &path,
        r#"
move_targets = [
    "not-a-table",
    123,
    { path = "D:\\Keep", alias = "  收藏  " },
    { path = "" },
    { path = "d:\\keep\\", alias = "重复" },
    { path = "E:\\Plain", alias = 12 }
]
"#,
    )
    .unwrap();
    let store = ConfigStore::load(&path);
    assert_eq!(
        store.config().move_targets,
        vec![
            MoveTarget {
                path: r"D:\Keep".to_owned(),
                alias: Some("收藏".to_owned()),
            },
            MoveTarget {
                path: r"E:\Plain".to_owned(),
                alias: None,
            },
        ]
    );
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("[[move_targets]]"), "{text}");

    // 标量或单表错型：整段丢弃并回空向量，不伤及其他字段。
    for (tag, body) in [
        (
            "move-targets-scalar",
            "move_targets = \"bad\"\n[playback]\ninterval_secs = 45\n",
        ),
        (
            "move-targets-single-table",
            "[move_targets]\npath = \"D:\\\\One\"\n[playback]\ninterval_secs = 45\n",
        ),
    ] {
        let path = temp_config(tag);
        fs::write(&path, body).unwrap();
        let store = ConfigStore::load(&path);
        assert!(store.config().move_targets.is_empty(), "{tag}");
        assert_eq!(store.config().playback.interval_secs, 45, "{tag}");
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("move_targets"), "{tag}: {text}");
    }
}

#[test]
fn set_move_targets_preserves_other_instances_and_global_keys() {
    let path = temp_config("move-targets-multi-instance");
    let mut a = ConfigStore::load_for_instance(&path, 1);
    let mut b = ConfigStore::load_for_instance(&path, 2);
    a.set_image_folder(Some(r"D:\A 图库")).unwrap();
    b.set_image_folder(Some(r"D:\B 图库")).unwrap();
    b.set_window_geometry(Some(500), Some(300), 640, 400)
        .unwrap();
    b.set_interval_secs(88).unwrap();

    // A 写入常用移动目录：不得回滚 B 的图库、几何与全局间隔。
    let targets = vec![MoveTarget {
        path: r"D:\归档".to_owned(),
        alias: Some("归档".to_owned()),
    }];
    a.set_move_targets(&targets).unwrap();

    let fresh_a = ConfigStore::load_for_instance(&path, 1);
    let fresh_b = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(fresh_a.config().move_targets, targets);
    assert_eq!(fresh_b.config().move_targets, targets);
    assert_eq!(fresh_a.config().image_folder.as_deref(), Some(r"D:\A 图库"));
    assert_eq!(fresh_b.config().image_folder.as_deref(), Some(r"D:\B 图库"));
    assert_eq!(
        (
            fresh_b.config().window.x,
            fresh_b.config().window.y,
            fresh_b.config().window.width,
            fresh_b.config().window.height
        ),
        (Some(500), Some(300), 640, 400)
    );
    assert_eq!(fresh_b.config().playback.interval_secs, 88);
}

#[test]
fn move_target_path_normalization_and_append_dedup_helpers() {
    assert_eq!(normalize_move_target_path(r"D:\Fav\"), r"d:\fav");
    assert_eq!(normalize_move_target_path("d:/fav///"), r"d:\fav");
    assert_eq!(normalize_move_target_path(r"\\?\D:\Fav\"), r"d:\fav");
    assert_eq!(
        normalize_move_target_path(r"\\?\UNC\Server\Share\"),
        r"\\server\share"
    );
    assert_eq!(
        normalize_move_target_path(r"D:\Pics\\.\Sub\..\Fav"),
        r"d:\pics\fav"
    );
    assert_eq!(normalize_move_target_path(r"C:\"), r"c:\");
    assert_eq!(normalize_move_target_path(r"c:///"), r"c:\");
    assert!(move_target_path_eq(r"D:\Anime", r"d:/anime\"));
    assert!(move_target_path_eq(r"D:\Anime", r"D:\.\Sub\..\Anime\\"));
    assert!(move_target_path_eq(r"C:\", r"c:\\"));
    assert!(!move_target_path_eq(r"C:\", r"C:\Anime"));

    let mut list = Vec::new();
    assert!(!append_move_target(&mut list, "   ", Some("空")));
    assert!(append_move_target(&mut list, r" D:\Fav ", Some("  精选  ")));
    assert!(!append_move_target(&mut list, r"d:/fav/", Some("重复")));
    assert!(append_move_target(&mut list, r"E:\Archive", Some("   ")));
    assert_eq!(
        list,
        vec![
            MoveTarget {
                path: r"D:\Fav".to_owned(),
                alias: Some("精选".to_owned()),
            },
            MoveTarget {
                path: r"E:\Archive".to_owned(),
                alias: None,
            },
        ]
    );
}

// ---------- 贴边停靠配置（贴边停靠专题工单 01） ----------

#[test]
fn edge_dock_defaults_to_off_and_round_trips_all_nine_states() {
    let path = temp_config("edge-dock-roundtrip");
    let mut store = ConfigStore::load(&path);
    assert_eq!(store.config().general.edge_dock, EdgeDock::OFF);
    let initial_text = fs::read_to_string(&path).unwrap();
    assert!(
        initial_text.contains("edge_dock = \"off\""),
        "{initial_text}"
    );

    for dock in [
        EdgeDock::LEFT,
        EdgeDock::RIGHT,
        EdgeDock::TOP,
        EdgeDock::BOTTOM,
        EdgeDock::TOP_LEFT,
        EdgeDock::TOP_RIGHT,
        EdgeDock::BOTTOM_LEFT,
        EdgeDock::BOTTOM_RIGHT,
        EdgeDock::OFF,
    ] {
        store.set_edge_dock(dock).unwrap();
        assert_eq!(store.config().general.edge_dock, dock);
        let reloaded = ConfigStore::load(&path);
        assert_eq!(reloaded.config().general.edge_dock, dock);
    }
}

#[test]
fn legacy_and_invalid_edge_dock_values_repair_to_off_without_clobbering_siblings() {
    let legacy_path = temp_config("edge-dock-legacy-missing");
    fs::write(
        &legacy_path,
        "[general]\nautostart = true\nwindow_snap = false\ncustom_note = \"keep\"\n",
    )
    .unwrap();
    let legacy = ConfigStore::load(&legacy_path);
    assert_eq!(legacy.config().general.edge_dock, EdgeDock::OFF);
    assert!(legacy.config().general.autostart);
    assert!(!legacy.config().general.window_snap);
    let repaired_text = fs::read_to_string(&legacy_path).unwrap();
    assert!(
        repaired_text.contains("edge_dock = \"off\""),
        "{repaired_text}"
    );
    assert!(
        repaired_text.contains("custom_note = \"keep\""),
        "{repaired_text}"
    );

    for (tag, body) in [
        (
            "edge-dock-invalid-str",
            "[general]\nwindow_snap = false\nedge_dock = \"diagonal\"\n",
        ),
        (
            "edge-dock-invalid-int",
            "[general]\nwindow_snap = false\nedge_dock = 42\n",
        ),
    ] {
        let path = temp_config(tag);
        fs::write(&path, body).unwrap();
        let store = ConfigStore::load(&path);
        assert_eq!(store.config().general.edge_dock, EdgeDock::OFF, "{tag}");
        assert!(!store.config().general.window_snap, "{tag}");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("edge_dock = \"off\""), "{tag}: {text}");
    }
}

#[test]
fn set_edge_dock_preserves_other_instances_and_global_keys() {
    let path = temp_config("edge-dock-isolation");
    let mut a = ConfigStore::load_for_instance(&path, 1);
    let mut b = ConfigStore::load_for_instance(&path, 2);
    b.set_image_folder(Some(r"D:\B 图库")).unwrap();
    b.set_window_geometry(Some(500), Some(300), 640, 400)
        .unwrap();
    b.set_interval_secs(75).unwrap();
    b.set_window_snap(false).unwrap();

    a.set_edge_dock(EdgeDock::TOP_RIGHT).unwrap();

    let fresh_b = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(fresh_b.config().general.edge_dock, EdgeDock::TOP_RIGHT);
    assert!(!fresh_b.config().general.window_snap);
    assert_eq!(fresh_b.config().playback.interval_secs, 75);
    assert_eq!(fresh_b.config().image_folder.as_deref(), Some(r"D:\B 图库"));
    assert_eq!(
        (
            fresh_b.config().window.x,
            fresh_b.config().window.y,
            fresh_b.config().window.width,
            fresh_b.config().window.height
        ),
        (Some(500), Some(300), 640, 400)
    );
}

#[test]
fn two_instances_keep_independent_resume_states_without_overwriting_each_other() {
    let path = temp_config("per-instance-resume");
    let mut a = ConfigStore::load_for_instance(&path, 1);
    let mut b = ConfigStore::load_for_instance(&path, 2);
    a.set_image_folder(Some(r"E:\picture\FolderA")).unwrap();
    b.set_image_folder(Some(r"E:\picture\FolderB")).unwrap();

    let a_seen = vec![
        r"E:\picture\FolderA\a1.jpg".to_owned(),
        r"E:\picture\FolderA\a2.jpg".to_owned(),
    ];
    let b_seen = vec![
        r"E:\picture\FolderB\b1.jpg".to_owned(),
        r"E:\picture\FolderB\b2.jpg".to_owned(),
        r"E:\picture\FolderB\b3.jpg".to_owned(),
    ];
    a.save_resume_state(Some(r"E:\picture\FolderA\a2.jpg"), &a_seen, &a_seen)
        .unwrap();
    b.save_resume_state(Some(r"E:\picture\FolderB\b3.jpg"), &b_seen, &b_seen)
        .unwrap();

    let fresh_a = ConfigStore::load_for_instance(&path, 1);
    let fresh_b = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(
        fresh_a.config().resume.current_image.as_deref(),
        Some(r"E:\picture\FolderA\a2.jpg")
    );
    assert_eq!(fresh_a.config().resume.round_seen, a_seen);
    assert_eq!(fresh_a.config().resume.history, a_seen);

    assert_eq!(
        fresh_b.config().resume.current_image.as_deref(),
        Some(r"E:\picture\FolderB\b3.jpg")
    );
    assert_eq!(fresh_b.config().resume.round_seen, b_seen);
    assert_eq!(fresh_b.config().resume.history, b_seen);

    // 全局 [general] 段不再出现续播键，且清除实例 1 续播不影响实例 2。
    let doc = fs::read_to_string(&path)
        .unwrap()
        .parse::<toml_edit::DocumentMut>()
        .unwrap();
    let general = doc["general"].as_table().unwrap();
    assert!(general.get("current_image").is_none());
    assert!(general.get("round_seen").is_none());
    assert!(general.get("history").is_none());

    a.save_resume_state(None, &[], &[]).unwrap();
    let fresh_a = ConfigStore::load_for_instance(&path, 1);
    let fresh_b = ConfigStore::load_for_instance(&path, 2);
    assert!(fresh_a.config().resume.is_empty());
    assert_eq!(
        fresh_b.config().resume.current_image.as_deref(),
        Some(r"E:\picture\FolderB\b3.jpg")
    );
}

#[test]
fn legacy_general_resume_migrates_to_matching_instance_and_clears_general() {
    let path = temp_config("legacy-general-resume-migrate");
    fs::write(
        &path,
        r#"
[playback]
mode = "sequential"
interval_secs = 1800

[general]
autostart = true
current_image = 'E:\picture\FolderB\b3.jpg'
round_seen = ['E:\picture\FolderB\b1.jpg', 'E:\picture\FolderB\b3.jpg']
history = ['E:\picture\FolderB\b1.jpg', 'E:\picture\FolderB\b3.jpg']

[[instances]]
number = 1
image_folder = 'E:\picture\FolderA'
running = true

[instances.window]
width = 480
height = 320

[[instances]]
number = 2
image_folder = 'E:\picture\FolderB'
running = true

[instances.window]
width = 480
height = 320
"#,
    )
    .unwrap();

    // 1 号先启动也会把旧 [general] 续播按所属图库迁进 2 号实例段并清理 [general]。
    let inst1 = ConfigStore::load_for_instance(&path, 1);
    assert!(inst1.config().resume.is_empty());

    let inst2 = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(
        inst2.config().resume.current_image.as_deref(),
        Some(r"E:\picture\FolderB\b3.jpg")
    );
    assert_eq!(
        inst2.config().resume.round_seen,
        vec![
            r"E:\picture\FolderB\b1.jpg".to_owned(),
            r"E:\picture\FolderB\b3.jpg".to_owned()
        ]
    );

    let doc = fs::read_to_string(&path)
        .unwrap()
        .parse::<toml_edit::DocumentMut>()
        .unwrap();
    let general = doc["general"].as_table().unwrap();
    assert!(general.get("current_image").is_none());
    assert!(general.get("round_seen").is_none());
    assert!(general.get("history").is_none());
}

#[test]
fn concurrent_multi_instance_updates_preserve_both_instances_without_lost_writes() {
    use std::sync::{Arc, Barrier};
    use std::thread;

    let path = temp_config("concurrent-multi-instance");
    {
        let mut s1 = ConfigStore::load_for_instance(&path, 1);
        s1.set_image_folder(Some(r"E:\picture\FolderA")).unwrap();
        let mut s2 = ConfigStore::load_for_instance(&path, 2);
        s2.set_image_folder(Some(r"E:\picture\FolderB")).unwrap();
    }

    let barrier = Arc::new(Barrier::new(2));
    let p1 = path.clone();
    let b1 = Arc::clone(&barrier);
    let t1 = thread::spawn(move || {
        let mut store = ConfigStore::load_for_instance(&p1, 1);
        b1.wait();
        let mut seen = Vec::new();
        for i in 1..=30 {
            let img = format!(r"E:\picture\FolderA\a_{i}.jpg");
            seen.push(img.clone());
            store.save_resume_state(Some(&img), &seen, &seen).unwrap();
            store
                .set_window_geometry(Some(i), Some(i), 480, 320)
                .unwrap();
        }
    });

    let p2 = path.clone();
    let b2 = Arc::clone(&barrier);
    let t2 = thread::spawn(move || {
        let mut store = ConfigStore::load_for_instance(&p2, 2);
        b2.wait();
        let mut seen = Vec::new();
        for i in 1..=30 {
            let img = format!(r"E:\picture\FolderB\b_{i}.jpg");
            seen.push(img.clone());
            store.save_resume_state(Some(&img), &seen, &seen).unwrap();
            store
                .set_window_geometry(Some(100 + i), Some(100 + i), 640, 480)
                .unwrap();
        }
    });

    t1.join().unwrap();
    t2.join().unwrap();

    let s1 = ConfigStore::load_for_instance(&path, 1);
    let s2 = ConfigStore::load_for_instance(&path, 2);
    assert_eq!(
        s1.config().image_folder.as_deref(),
        Some(r"E:\picture\FolderA")
    );
    assert_eq!(
        s2.config().image_folder.as_deref(),
        Some(r"E:\picture\FolderB")
    );
    assert_eq!(
        s1.config().resume.current_image.as_deref(),
        Some(r"E:\picture\FolderA\a_30.jpg")
    );
    assert_eq!(s1.config().resume.round_seen.len(), 30);
    assert_eq!(s1.config().window.x, Some(30));

    assert_eq!(
        s2.config().resume.current_image.as_deref(),
        Some(r"E:\picture\FolderB\b_30.jpg")
    );
    assert_eq!(s2.config().resume.round_seen.len(), 30);
    assert_eq!(s2.config().window.x, Some(130));
}
