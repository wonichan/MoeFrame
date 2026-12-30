//! 悬停相对路径浮层纯逻辑集成测试：相对路径计算与回退、单行智能省略、
//! 悬停停留/淡入/淡出/抑制状态机时序。

use moe_frame::hover_path::{
    elide_path_single_line, elide_path_with_size_single_line, format_file_size,
    relative_display_path, HoverRevealState, HoverWakeup, HOVER_DWELL_MS, HOVER_FADE_IN_MS,
    HOVER_FADE_OUT_MS,
};
use std::path::Path;

#[test]
fn relative_display_path_strips_library_root_and_preserves_subdirectories() {
    let root = Path::new(r"D:\Collections\Anime");
    assert_eq!(
        relative_display_path(
            Some(root),
            Path::new(r"D:\Collections\Anime\2025\夏\01.jpg")
        ),
        r"2025\夏\01.jpg"
    );
    assert_eq!(
        relative_display_path(Some(root), Path::new(r"D:\Collections\Anime\cover.png")),
        "cover.png"
    );
}

#[test]
fn relative_display_path_handles_windows_normalization_while_preserving_casing() {
    // 大小写不敏感、正反斜杠、扩展长度前缀 \\?\、. / .. 与多余分隔符，同时保留剩余段原大小写。
    assert_eq!(
        relative_display_path(
            Some(Path::new(r"d:/collections/Anime/")),
            Path::new(r"\\?\D:\COLLECTIONS\anime\\\Sub\..\2025\.\ArtistName\01_Final.JPG"),
        ),
        r"2025\ArtistName\01_Final.JPG"
    );

    // UNC 与 \\?\UNC\ 混用，大小写不同，正常剥离共享根前缀。
    assert_eq!(
        relative_display_path(
            Some(Path::new(r"\\NAS\Share\Photos")),
            Path::new(r"\\?\UNC\nas\share\photos\Trip\Day1\IMG_001.png"),
        ),
        r"Trip\Day1\IMG_001.png"
    );

    // 图库位于盘符根目录或 UNC 共享根目录。
    assert_eq!(
        relative_display_path(Some(Path::new(r"E:\")), Path::new(r"e:/Wallpapers/02.webp")),
        r"Wallpapers\02.webp"
    );
    assert_eq!(
        relative_display_path(
            Some(Path::new(r"\\NAS\Share")),
            Path::new(r"\\nas\share\root.png"),
        ),
        "root.png"
    );
}

#[test]
fn relative_display_path_falls_back_to_filename_or_raw_text_when_unstrippable() {
    // 根目录缺失：回退纯文件名。
    assert_eq!(
        relative_display_path(None, Path::new(r"D:\Photos\2025\01.jpg")),
        "01.jpg"
    );
    // 前缀名称相似但非子目录（如 Anime vs Anime2）：绝不误剥离。
    assert_eq!(
        relative_display_path(
            Some(Path::new(r"D:\Collections\Anime")),
            Path::new(r"D:\Collections\Anime2\Sub\01.jpg"),
        ),
        "01.jpg"
    );
    // 不同盘符或符号链接跨路径：回退纯文件名。
    assert_eq!(
        relative_display_path(
            Some(Path::new(r"C:\Photos")),
            Path::new(r"D:\External\pic.png"),
        ),
        "pic.png"
    );
    // 图像路径与根路径完全相同（退化情形）：不输出空串，回退文件名。
    assert_eq!(
        relative_display_path(
            Some(Path::new(r"D:\Photos\01.jpg")),
            Path::new(r"d:/photos/01.jpg"),
        ),
        "01.jpg"
    );
    // 极端无文件名段兜底：输出原路径展示文本。
    assert_eq!(relative_display_path(None, Path::new(r"C:\")), r"C:\");
    assert_eq!(
        relative_display_path(None, Path::new(r"\\NAS\Share")),
        r"\\NAS\Share"
    );
}

fn char_units(s: &str) -> f32 {
    s.chars()
        .map(|c| if c.is_ascii() { 1.0 } else { 2.0 })
        .sum()
}

#[test]
fn elide_path_single_line_keeps_full_path_or_left_elides_ancestor_dirs() {
    let path = r"2025\Summer\ArtistA\01.jpg";
    // 完整宽度 26 单位：足够时原样返回。
    assert_eq!(elide_path_single_line(path, 26.0, char_units), path);

    // 25 单位容不下完整路径：保留尽量多的末级目录与完整文件名。
    // "…\Summer\ArtistA\01.jpg" = 2 + 1 + 6 + 1 + 7 + 1 + 6 = 24 单位（'…' 占 2 单位）。
    assert_eq!(
        elide_path_single_line(path, 24.0, char_units),
        r"…\Summer\ArtistA\01.jpg"
    );

    // 18 单位：退一步保留最末级目录 "…\ArtistA\01.jpg"（2 + 1 + 7 + 1 + 6 = 17）。
    assert_eq!(
        elide_path_single_line(path, 17.0, char_units),
        r"…\ArtistA\01.jpg"
    );

    // 10 单位：连最末级目录也容不下，退化为 "…\01.jpg"（2 + 1 + 6 = 9）。
    assert_eq!(elide_path_single_line(path, 9.0, char_units), r"…\01.jpg");
}

#[test]
fn elide_path_single_line_middle_elides_long_filename_on_utf8_boundaries() {
    // 含目录但文件名极长："…\超长中文插画标题名称.png" = 2 + 1 + 20 + 4 = 27 单位。
    // 可用 19 单位时保留 "…\" 与 ".png" 并对文件名主体做中间省略，保留首尾中文字符。
    let subdir_long = r"2025\夏\超长中文插画标题名称.png";
    let elided_sub = elide_path_single_line(subdir_long, 19.0, char_units);
    assert!(
        elided_sub.starts_with(r"…\") && elided_sub.ends_with(".png"),
        "expected subdir ellipsis and extension preserved, got: {elided_sub}"
    );
    assert!(elided_sub.contains('超') && elided_sub.contains('称'));
    assert!(elided_sub.contains('…'));
    assert!(char_units(&elided_sub) <= 19.0);

    // 根目录直属超长文件名（含日文与 ASCII）："さくらイラスト最終版_01.webp" = 22 + 3 + 5 = 30 单位。
    let root_long = "さくらイラスト最終版_01.webp";
    let elided_root = elide_path_single_line(root_long, 18.0, char_units);
    assert!(
        !elided_root.starts_with(r"…\") && elided_root.ends_with(".webp"),
        "root file must not gain subdir prefix: {elided_root}"
    );
    assert!(elided_root.starts_with("さ") && elided_root.contains('…'));
    assert!(char_units(&elided_root) <= 18.0);

    // 无扩展名文件也能中间省略保留首尾。
    let no_ext = "abcdefghijklmno";
    let elided_no_ext = elide_path_single_line(no_ext, 9.0, char_units);
    assert!(elided_no_ext.starts_with('a') && elided_no_ext.ends_with('o'));
    assert!(elided_no_ext.contains('…'));
    assert!(char_units(&elided_no_ext) <= 9.0);

    // 极端窄宽边界：绝不超出可用宽度且不会在多字节字符中间崩坏。
    assert_eq!(elide_path_single_line(root_long, 0.0, char_units), "");
    let tiny = elide_path_single_line(root_long, 3.0, char_units);
    assert!(char_units(&tiny) <= 3.0);
}

fn narrow_ellipsis_units(s: &str) -> f32 {
    s.chars()
        .map(|c| match c {
            '…' => 0.5,
            'W' => 2.0,
            c if c.is_ascii() => 1.0,
            _ => 2.0,
        })
        .sum()
}

#[test]
fn elide_path_single_line_avoids_inflated_short_stem_ellipsis_and_prefers_plain_filename() {
    // 1. 单字主名含目录（2025\a.png）：从 …\a.png 干净退化到纯文件名 a.png，绝不产出更长的 a….png 或 …\….png。
    // char_units 下："2025\a.png"=10, "…\a.png"=8, "a.png"=5, "a….png"=7, "…\….png"=9, "….png"=6。
    assert_eq!(
        elide_path_single_line(r"2025\a.png", 8.0, char_units),
        r"…\a.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\a.png", 7.0, char_units),
        "a.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\a.png", 6.0, char_units),
        "a.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\a.png", 5.0, char_units),
        "a.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\a.png", 4.0, char_units),
        "a.…"
    );

    // 即使在省略号极窄的字体下（'…'=0.5），单字主名也绝不变成 "a….png"（比 "a.png" 更长）。
    assert_eq!(
        elide_path_single_line(r"2025\a.png", 6.0, narrow_ellipsis_units),
        "a.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\a.png", 4.5, narrow_ellipsis_units),
        "….png"
    );

    // 2. 根目录单字主名（a.png）：绝不出现 "a….png"，直接按 "…{ext}"（若更窄）→ "head…" 退化。
    assert_eq!(elide_path_single_line("a.png", 5.0, char_units), "a.png");
    assert_eq!(elide_path_single_line("a.png", 4.5, char_units), "a.…");
    assert_eq!(
        elide_path_single_line("a.png", 4.5, narrow_ellipsis_units),
        "….png"
    );
    assert_eq!(
        elide_path_single_line("a.png", 4.0, narrow_ellipsis_units),
        "a.p…"
    );
    assert_eq!(
        elide_path_single_line("a.png", 3.0, narrow_ellipsis_units),
        "a.…"
    );

    // 3. 双字主名含目录（2025\ab.png）：
    // - 在 '…' 比字母宽（char_units: "…\a….png"=10 > "…\ab.png"=9, "a….png"=7 > "ab.png"=6）时，
    //   不产出更长的 "…\a….png" / "a….png"，依次经 "…\ab.png" → "ab.png" → "ab.…" 退化。
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 9.0, char_units),
        r"…\ab.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 8.0, char_units),
        "ab.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 7.0, char_units),
        "ab.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 6.0, char_units),
        "ab.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 5.0, char_units),
        "ab.…"
    );

    // - 在省略号严格短于被省字符的字体下（narrow_ellipsis_units: '…'=0.5 < 'b'=1.0）：
    //   "…\ab.png"=7.5, "…\a….png"=7.0, "ab.png"=6.0, "a….png"=5.5, "….png"=4.5。
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 7.5, narrow_ellipsis_units),
        r"…\ab.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 7.0, narrow_ellipsis_units),
        r"…\a….png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 6.0, narrow_ellipsis_units),
        "ab.png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 5.5, narrow_ellipsis_units),
        "a….png"
    );
    assert_eq!(
        elide_path_single_line(r"2025\ab.png", 4.5, narrow_ellipsis_units),
        "….png"
    );
}

#[test]
fn hover_state_dwells_300ms_without_reset_on_inner_move_and_cancels_cleanly_on_early_exit() {
    assert_eq!(HOVER_DWELL_MS, 300);
    assert_eq!(HOVER_FADE_IN_MS, 150);
    assert_eq!(HOVER_FADE_OUT_MS, 120);

    let mut state = HoverRevealState::new();

    // 初始全隐稳态：无唤醒。
    let idle = state.update(false, false, 1_000);
    assert_eq!(idle.opacity, 0.0);
    assert_eq!(idle.wakeup, HoverWakeup::None);

    // 首次进入：预约 300ms 到期单次唤醒。
    let enter = state.update(true, false, 1_000);
    assert_eq!(enter.opacity, 0.0);
    assert_eq!(enter.wakeup, HoverWakeup::DwellUntil(1_300));

    // 区域内微动：不重置 1_300 截止时刻。
    let inner_move = state.update(true, false, 1_200);
    assert_eq!(inner_move.opacity, 0.0);
    assert_eq!(inner_move.wakeup, HoverWakeup::DwellUntil(1_300));

    // 未满 300ms 移出：立即回到全隐稳态，不触发淡出，无唤醒。
    let early_exit = state.update(false, false, 1_299);
    assert_eq!(early_exit.opacity, 0.0);
    assert_eq!(early_exit.wakeup, HoverWakeup::None);

    // 再次进入：重新从当前时刻计满 300ms。
    let reenter = state.update(true, false, 1_500);
    assert_eq!(reenter.opacity, 0.0);
    assert_eq!(reenter.wakeup, HoverWakeup::DwellUntil(1_800));
}

#[test]
fn hover_state_fades_in_150ms_rests_idle_then_fades_out_120ms_to_zero_redraw() {
    let mut state = HoverRevealState::new();
    assert_eq!(
        state.update(true, false, 1_000).wakeup,
        HoverWakeup::DwellUntil(1_300)
    );

    // 满 300ms：启动 150ms 淡入。
    let start_in = state.update(true, false, 1_300);
    assert_eq!(start_in.opacity, 0.0);
    assert_eq!(start_in.wakeup, HoverWakeup::AnimateUntil(1_450));

    // 淡入半程（+75ms）：不透明度 0.5，继续动画唤醒。
    let mid_in = state.update(true, false, 1_375);
    assert!(
        (mid_in.opacity - 0.5).abs() < 1e-4,
        "got {}",
        mid_in.opacity
    );
    assert_eq!(mid_in.wakeup, HoverWakeup::AnimateUntil(1_450));

    // 满 150ms：到达全显稳态，返回无唤醒（静止零重绘）。
    let visible = state.update(true, false, 1_450);
    assert_eq!(visible.opacity, 1.0);
    assert_eq!(visible.wakeup, HoverWakeup::None);

    // 保持稳态不动：持续无唤醒。
    let still_visible = state.update(true, false, 5_000);
    assert_eq!(still_visible.opacity, 1.0);
    assert_eq!(still_visible.wakeup, HoverWakeup::None);

    // 移出画面区：启动 120ms 淡出。
    let start_out = state.update(false, false, 5_000);
    assert_eq!(start_out.opacity, 1.0);
    assert_eq!(start_out.wakeup, HoverWakeup::AnimateUntil(5_120));

    // 淡出半程（+60ms）：不透明度 0.5。
    let mid_out = state.update(false, false, 5_060);
    assert!(
        (mid_out.opacity - 0.5).abs() < 1e-4,
        "got {}",
        mid_out.opacity
    );
    assert_eq!(mid_out.wakeup, HoverWakeup::AnimateUntil(5_120));

    // 满 120ms：归零并回到全隐稳态无唤醒。
    let hidden = state.update(false, false, 5_120);
    assert_eq!(hidden.opacity, 0.0);
    assert_eq!(hidden.wakeup, HoverWakeup::None);
}

#[test]
fn hover_state_transitions_smoothly_across_mid_fade_reversals_and_resets_on_suppression() {
    let mut state = HoverRevealState::new();
    state.update(true, false, 0);
    state.update(true, false, 300);

    // 淡入一半（opacity = 0.5）时提前移出：从 0.5 按比例淡出（0.5 * 120 = 60ms）。
    let mid_in_exit = state.update(false, false, 375);
    assert!((mid_in_exit.opacity - 0.5).abs() < 1e-4);
    assert_eq!(mid_in_exit.wakeup, HoverWakeup::AnimateUntil(435));

    // 经过 30ms（淡出到 0.25）时重新移入：从 0.25 直接平滑折返淡入（0.75 * 150 = 112.5 → ceil 113ms），绝不归零重等。
    let reenter_mid_out = state.update(true, false, 405);
    assert!(
        (reenter_mid_out.opacity - 0.25).abs() < 1e-4,
        "expected smooth reversal from 0.25, got {}",
        reenter_mid_out.opacity
    );
    assert_eq!(reenter_mid_out.wakeup, HoverWakeup::AnimateUntil(518));

    // 再过 60ms：不透明度上升至 0.25 + 60/150 = 0.65。
    let resumed_in = state.update(true, false, 465);
    assert!(
        (resumed_in.opacity - 0.65).abs() < 1e-4,
        "got {}",
        resumed_in.opacity
    );

    // 到达全显后触发抑制：立即清零并回到全隐稳态无唤醒（不拖尾淡出）。
    let full = state.update(true, false, 520);
    assert_eq!(full.opacity, 1.0);
    let suppressed = state.update(true, true, 600);
    assert_eq!(suppressed.opacity, 0.0);
    assert_eq!(suppressed.wakeup, HoverWakeup::None);

    // 抑制解除且指针仍在区域内：重新按 300ms 等待期起计。
    let after_release = state.update(true, false, 700);
    assert_eq!(after_release.opacity, 0.0);
    assert_eq!(after_release.wakeup, HoverWakeup::DwellUntil(1_000));

    // 淡出完成后再移入：同样重新走 300ms 等待期。
    state.update(true, false, 1_150); // 1_000..1_150 淡入满
    assert_eq!(
        state.update(false, false, 1_200).wakeup,
        HoverWakeup::AnimateUntil(1_320)
    );
    assert_eq!(
        state.update(true, false, 1_320).wakeup,
        HoverWakeup::DwellUntil(1_620)
    );
}

#[test]
fn format_file_size_uses_1024_units_rounding_and_carry_up_boundaries() {
    assert_eq!(format_file_size(0), "< 1 KB");
    assert_eq!(format_file_size(1), "< 1 KB");
    assert_eq!(format_file_size(1_023), "< 1 KB");

    assert_eq!(format_file_size(1_024), "1 KB");
    assert_eq!(format_file_size(1_535), "1 KB");
    assert_eq!(format_file_size(1_536), "2 KB");

    assert_eq!(format_file_size(1_048_063), "1023 KB");
    assert_eq!(format_file_size(1_048_064), "1.00 MB");

    assert_eq!(format_file_size(1_048_576), "1.00 MB");
    assert_eq!(format_file_size(2_464_154), "2.35 MB");

    assert_eq!(format_file_size(1_073_736_581), "1023.99 MB");
    assert_eq!(format_file_size(1_073_736_582), "1.00 GB");

    assert_eq!(format_file_size(1_073_741_824), "1.00 GB");
    assert_eq!(format_file_size(1_342_177_280), "1.25 GB");
    assert_eq!(format_file_size(u64::MAX), "17179869184.00 GB");
}

#[test]
fn elide_path_with_size_single_line_handles_guards_and_none_fallback() {
    assert_eq!(
        elide_path_with_size_single_line("", Some(2_464_154), 100.0, char_units),
        ""
    );
    for bad_width in [0.0, -5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            elide_path_with_size_single_line(
                r"2025\Summer\01.jpg",
                Some(2_464_154),
                bad_width,
                char_units
            ),
            ""
        );
    }

    let path = r"2025\Summer\ArtistA\01.jpg";
    for width in [30.0, 24.0, 17.0, 9.0, 3.0] {
        assert_eq!(
            elide_path_with_size_single_line(path, None, width, char_units),
            elide_path_single_line(path, width, char_units)
        );
    }
}

#[test]
fn elide_path_with_size_single_line_narrows_in_three_tiers_across_root_and_cjk_paths() {
    let mb_235 = 2_464_154; // " · 2.35 MB" 在 char_units 下宽 11.0（'·' 计 2.0）
    let kb_512 = 524_288; // " · 512 KB" 在 char_units 下宽 10.0

    // 1. 宽度充足：完整拼接 "<相对路径> · <大小>"。
    let path = r"2025\Summer\01.jpg";
    assert_eq!(
        elide_path_with_size_single_line(path, Some(mb_235), 29.0, char_units),
        r"2025\Summer\01.jpg · 2.35 MB"
    );
    assert_eq!(
        elide_path_with_size_single_line("cover.png", Some(kb_512), 19.0, char_units),
        "cover.png · 512 KB"
    );

    // 2. 中度窄窗：固定保留 " · <大小>"，向左省略前置目录。
    assert_eq!(
        elide_path_with_size_single_line(path, Some(mb_235), 28.0, char_units),
        r"…\Summer\01.jpg · 2.35 MB"
    );
    assert_eq!(
        elide_path_with_size_single_line(path, Some(mb_235), 20.0, char_units),
        r"…\01.jpg · 2.35 MB"
    );

    // 3. 中度窄窗（中文/日文多字节字符）：保后缀并对文件名主名做字符边界中间省略。
    let subdir_long = r"2025\夏\超长中文插画标题名称.png";
    let elided_sub = elide_path_with_size_single_line(subdir_long, Some(mb_235), 30.0, char_units);
    assert!(
        elided_sub.starts_with(r"…\") && elided_sub.ends_with(".png · 2.35 MB"),
        "expected subdir ellipsis and suffix preserved, got: {elided_sub}"
    );
    assert!(elided_sub.contains('超') && elided_sub.contains('称') && elided_sub.contains('…'));
    assert!(char_units(&elided_sub) <= 30.0);

    let root_long = "さくらイラスト最終版_01.webp";
    let elided_root = elide_path_with_size_single_line(root_long, Some(kb_512), 28.0, char_units);
    assert!(
        !elided_root.starts_with(r"…\") && elided_root.ends_with(".webp · 512 KB"),
        "root file must not gain subdir prefix: {elided_root}"
    );
    assert!(elided_root.starts_with('さ') && elided_root.contains('…'));
    assert!(char_units(&elided_root) <= 28.0);

    // 4. 极窄窗：携带大小会使左侧路径退化为纯 "…" 或空串时，舍弃后缀回退纯路径省略。
    let short_path = r"2025\01.jpg"; // 11.0 单位
    assert_eq!(elide_path_single_line(short_path, 2.0, char_units), "…");
    assert_eq!(
        elide_path_with_size_single_line(short_path, Some(mb_235), 13.0, char_units),
        short_path
    );
    assert_eq!(
        elide_path_with_size_single_line(short_path, Some(mb_235), 12.0, char_units),
        short_path
    );
    assert_eq!(
        elide_path_with_size_single_line(short_path, Some(mb_235), 1.0, char_units),
        ""
    );

    // 5. 原路径本身就是 "…" 时：宽足可携带大小，超窄回退纯 "…"。
    assert_eq!(
        elide_path_with_size_single_line("…", Some(kb_512), 12.0, char_units),
        "… · 512 KB"
    );
    assert_eq!(
        elide_path_with_size_single_line("…", Some(kb_512), 11.0, char_units),
        "…"
    );
}

#[test]
fn elide_path_with_size_single_line_retries_on_kerning_overflow_and_falls_back_cleanly() {
    let mb_235 = 2_464_154; // isolated " · 2.35 MB" = 11.0
    let path = r"2025\Summer\ArtistA\01.jpg"; // 26.0

    // 模拟字偶距：路径与 " · " 相接时额外多出 1.2 单位。
    // max_width = 29.0：
    // - 首次扣除孤立后缀宽 11.0 得到 18.0，路径省略为 "…\ArtistA\01.jpg"（17.0）；
    // - 拼回后缀后真实宽 = 17.0 + 11.0 + 1.2 = 29.2 > 29.0；
    // - 按 path_width.min(avail) - overflow = 16.8 有界收窄重试，产出 "…\01.jpg · 2.35 MB"（21.2）。
    let kerning_units = |s: &str| {
        char_units(s)
            + if !s.starts_with(" · ") && s.contains(" · ") {
                1.2
            } else {
                0.0
            }
    };
    let fitted = elide_path_with_size_single_line(path, Some(mb_235), 29.0, kerning_units);
    assert_eq!(fitted, r"…\01.jpg · 2.35 MB");
    assert!(kerning_units(&fitted) <= 29.0);

    // 极端字偶距膨胀导致任何非空路径 + 后缀都无法容纳：安全回退纯路径省略。
    let heavy_kerning = |s: &str| {
        char_units(s)
            + if !s.starts_with(" · ") && s.contains(" · ") {
                20.0
            } else {
                0.0
            }
    };
    assert_eq!(
        elide_path_with_size_single_line(r"2025\01.jpg", Some(mb_235), 25.0, heavy_kerning),
        r"2025\01.jpg"
    );
}
