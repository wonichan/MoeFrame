//! 悬停相对路径浮层纯逻辑：图库相对路径计算、单行智能省略与停留/淡入淡出状态机。
//!
//! 本模块不依赖任何 GUI 与操作系统 API，供正式相框与集成测试共用。

use crate::image_ops::parse_windows_path;
use std::path::Path;

/// 计算图片相对于图库根目录的显示路径：
/// 遵循 Windows 路径规范化口径（大小写不敏感、统一斜杠方向、兼容 `\\?\` 与 UNC 前缀、
/// 折叠 `.` / `..` 与冗余分隔符）剥离图库根前缀，以原生 `\` 拼接剩余子目录与完整文件名；
/// 位于图库根目录时输出纯文件名；根目录缺失或无法剥离前缀时回退纯文件名（兜底原路径文本）。
pub fn relative_display_path(library_root: Option<&Path>, image_path: &Path) -> String {
    let image_raw = image_path.to_string_lossy();
    let Some(image) = parse_windows_path(&image_raw) else {
        return image_raw.into_owned();
    };

    if let Some(root_parsed) = library_root.and_then(|p| parse_windows_path(&p.to_string_lossy())) {
        if image.root.same_ignore_case(&root_parsed.root)
            && image.segments.len() > root_parsed.segments.len()
            && root_parsed
                .segments
                .iter()
                .zip(image.segments.iter())
                .all(|(r, i)| r.to_lowercase() == i.to_lowercase())
        {
            return image.segments[root_parsed.segments.len()..].join("\\");
        }
    }

    image.segments.last().cloned().unwrap_or(image.trimmed_raw)
}

fn split_filename_stem_ext(filename: &str) -> (&str, &str) {
    match filename.rfind('.') {
        Some(dot) if dot > 0 => (&filename[..dot], &filename[dot..]),
        _ => (filename, ""),
    }
}

fn try_middle_elide_with_prefix<F>(
    prefix: &str,
    stem: &str,
    stem_chars: &[char],
    ext: &str,
    max_width: f32,
    measure: &mut F,
) -> Option<String>
where
    F: FnMut(&str) -> f32,
{
    if stem_chars.len() <= 1 {
        return None;
    }
    if stem_chars.len() >= 3 {
        for keep in (2..stem_chars.len()).rev() {
            let head_len = keep.div_ceil(2);
            let tail_len = keep - head_len;
            let head: String = stem_chars[..head_len].iter().collect();
            let tail: String = stem_chars[stem_chars.len() - tail_len..].iter().collect();
            let candidate = format!("{prefix}{head}…{tail}{ext}");
            if measure(&candidate) <= max_width {
                return Some(candidate);
            }
        }
    }
    let candidate = format!("{prefix}{}…{ext}", stem_chars[0]);
    if measure(&candidate) <= max_width
        && (stem_chars.len() >= 3 || measure(&candidate) < measure(&format!("{prefix}{stem}{ext}")))
    {
        return Some(candidate);
    }
    None
}

/// 单行智能省略：
/// 1. 完整路径宽度不超过 `max_width` 时原样返回；
/// 2. 含目录层级时，保留末尾完整文件名（含扩展名）并从左侧逐级省略前置目录，
///    冠以 `…\`（如 `…\子目录\文件名.ext`，最窄退化至 `…\文件名.ext`）；
/// 3. 连 `…\文件名.ext`（或根目录纯文件名）仍超宽时，先在带 `…\` 前缀下对文件名主名做中间省略；
///    若仍超宽，先回退不带 `…\` 的完整纯文件名（仅当其拟合且不退化为更宽短名省略），
///    再依次尝试无前缀中间省略、`…{ext}` 与 `head…`。
pub fn elide_path_single_line<F>(path: &str, max_width: f32, mut measure: F) -> String
where
    F: FnMut(&str) -> f32,
{
    if path.is_empty() || !max_width.is_finite() || max_width <= 0.0 {
        return String::new();
    }
    if measure(path) <= max_width {
        return path.to_owned();
    }

    let segments: Vec<&str> = path.split('\\').filter(|seg| !seg.is_empty()).collect();
    if segments.is_empty() {
        return String::new();
    }
    let dirs = &segments[..segments.len() - 1];
    let filename = segments[segments.len() - 1];

    if !dirs.is_empty() {
        for drop_count in 1..=dirs.len() {
            let candidate = if drop_count < dirs.len() {
                format!("…\\{}\\{filename}", dirs[drop_count..].join("\\"))
            } else {
                format!("…\\{filename}")
            };
            if measure(&candidate) <= max_width {
                return candidate;
            }
        }
    }

    let (stem, ext) = split_filename_stem_ext(filename);
    let stem_chars: Vec<char> = stem.chars().collect();
    let has_dirs = !dirs.is_empty();

    if has_dirs {
        if let Some(found) =
            try_middle_elide_with_prefix("…\\", stem, &stem_chars, ext, max_width, &mut measure)
        {
            return found;
        }
        if measure(filename) <= max_width {
            return filename.to_owned();
        }
    }
    if let Some(found) =
        try_middle_elide_with_prefix("", stem, &stem_chars, ext, max_width, &mut measure)
    {
        return found;
    }

    if !ext.is_empty() {
        let candidate = format!("…{ext}");
        if measure(&candidate) <= max_width {
            return candidate;
        }
    }

    let full_chars: Vec<char> = filename.chars().collect();
    for keep in (1..full_chars.len()).rev() {
        let head: String = full_chars[..keep].iter().collect();
        let candidate = format!("{head}…");
        if measure(&candidate) <= max_width {
            return candidate;
        }
    }

    if measure("…") <= max_width {
        "…".to_owned()
    } else {
        String::new()
    }
}

const BYTES_PER_KB: u128 = 1_024;
const BYTES_PER_MB: u128 = 1_024 * BYTES_PER_KB;
const BYTES_PER_GB: u128 = 1_024 * BYTES_PER_MB;

/// 按 1024 进制格式化磁盘文件大小（对齐 Windows 口径，全程 `u128` 整数四舍五入防浮点漂移与溢出）：
/// - 小于 `1024` 字节（含 `0`）：固定 `< 1 KB`；
/// - `1 KB` 至小于 `1 MB`：整数 `KB`，达 `1024` 自动进位为 `1.00 MB`；
/// - `1 MB` 至小于 `1 GB`：保留两位小数的 `MB`，达 `1024.00` 自动进位为 `1.00 GB`；
/// - `1 GB` 及以上：保留两位小数的 `GB`。
pub fn format_file_size(bytes: u64) -> String {
    let b = u128::from(bytes);
    if b < BYTES_PER_KB {
        return "< 1 KB".to_owned();
    }
    if b < BYTES_PER_MB {
        let kb = (b + BYTES_PER_KB / 2) / BYTES_PER_KB;
        if kb >= 1_024 {
            return "1.00 MB".to_owned();
        }
        return format!("{kb} KB");
    }
    if b < BYTES_PER_GB {
        let mb_hundredths = (b * 100 + BYTES_PER_MB / 2) / BYTES_PER_MB;
        if mb_hundredths >= 102_400 {
            return "1.00 GB".to_owned();
        }
        return format!("{}.{:02} MB", mb_hundredths / 100, mb_hundredths % 100);
    }
    let gb_hundredths = (b * 100 + BYTES_PER_GB / 2) / BYTES_PER_GB;
    format!("{}.{:02} GB", gb_hundredths / 100, gb_hundredths % 100)
}

const MAX_KERNING_RETRIES: usize = 8;

/// 单行相对路径与文件大小组合省略（三级降级）：
/// 1. `path` 为空或 `max_width` 非正/非有限值返回空串；
/// 2. `file_size_bytes` 为 `None` 时直接委托 `elide_path_single_line`；
/// 3. 宽度充足时返回 `<path> · <大小>`；
/// 4. 超宽时扣除 ` · <大小>` 宽度对左侧路径调用 `elide_path_single_line`，
///    并用 `measure` 校验拼回后缀后的真实宽度（字偶距微溢时按
///    `path_width.min(avail_for_path) - overflow` 有界收窄重试），
///    若左侧非空且未退化为纯 `…`（原路径本身为 `…` 除外）则返回 `<省略后路径> · <大小>`；
/// 5. 否则舍弃大小后缀，回退纯路径单行省略 `elide_path_single_line(path, max_width, measure)`。
pub fn elide_path_with_size_single_line<F>(
    path: &str,
    file_size_bytes: Option<u64>,
    max_width: f32,
    mut measure: F,
) -> String
where
    F: FnMut(&str) -> f32,
{
    if path.is_empty() || !max_width.is_finite() || max_width <= 0.0 {
        return String::new();
    }
    let Some(bytes) = file_size_bytes else {
        return elide_path_single_line(path, max_width, measure);
    };

    let suffix = format!(" · {}", format_file_size(bytes));
    let full = format!("{path}{suffix}");
    if measure(&full) <= max_width {
        return full;
    }

    let suffix_width = measure(&suffix);
    if suffix_width.is_finite() {
        let mut avail_for_path = max_width - suffix_width;
        for _ in 0..MAX_KERNING_RETRIES {
            if !avail_for_path.is_finite() || avail_for_path <= 0.0 {
                break;
            }
            let elided_path = elide_path_single_line(path, avail_for_path, &mut measure);
            if elided_path.is_empty() || (elided_path == "…" && path != "…") {
                break;
            }
            let candidate = format!("{elided_path}{suffix}");
            let candidate_width = measure(&candidate);
            if candidate_width <= max_width {
                return candidate;
            }
            let overflow = candidate_width - max_width;
            if !overflow.is_finite() || overflow <= 0.0 {
                break;
            }
            let path_width = measure(&elided_path);
            if !path_width.is_finite() {
                break;
            }
            let next_avail = path_width.min(avail_for_path) - overflow;
            if !next_avail.is_finite() || next_avail <= 0.0 || next_avail >= avail_for_path {
                break;
            }
            avail_for_path = next_avail;
        }
    }

    elide_path_single_line(path, max_width, measure)
}

/// 悬停相对路径浮层进入画面区域后的停留延迟（毫秒）。
pub const HOVER_DWELL_MS: u64 = 300;
/// 悬停相对路径浮层的完整淡入时长（毫秒）。
pub const HOVER_FADE_IN_MS: u64 = 150;
/// 悬停相对路径浮层的完整淡出时长（毫秒）。
pub const HOVER_FADE_OUT_MS: u64 = 120;

/// 悬停状态机向宿主帧尾提交的唤醒需求。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoverWakeup {
    /// 全隐或全显稳态：不需要唤醒，守住静止零重绘基线。
    #[default]
    None,
    /// 停留等待期：仅预约单一到期截止时刻。
    DwellUntil(u64),
    /// 淡入或淡出过渡期：按短帧节奏推进直到截止时刻。
    AnimateUntil(u64),
}

/// 悬停状态机每帧输出的渲染与调度快照。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HoverFrame {
    pub opacity: f32,
    pub wakeup: HoverWakeup,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum HoverPhase {
    Hidden,
    Waiting { entered_ms: u64 },
    FadingIn { started_ms: u64, start_opacity: f32 },
    Visible,
    FadingOut { started_ms: u64, start_opacity: f32 },
}

/// 悬停相对路径浮层的纯时序状态机（不持有路径文本或 GUI 句柄）。
#[derive(Clone, Copy, Debug)]
pub struct HoverRevealState {
    phase: HoverPhase,
}

impl Default for HoverRevealState {
    fn default() -> Self {
        Self::new()
    }
}

impl HoverRevealState {
    pub fn new() -> Self {
        Self {
            phase: HoverPhase::Hidden,
        }
    }

    /// 推进一帧状态：接收当前指针是否位于画面区域内、是否存在抑制条件及单调墙钟毫秒，
    /// 返回当前不透明度 `[0.0, 1.0]` 与下一帧唤醒建议。
    pub fn update(&mut self, inside_image: bool, suppressed: bool, now_ms: u64) -> HoverFrame {
        if suppressed {
            self.phase = HoverPhase::Hidden;
            return HoverFrame {
                opacity: 0.0,
                wakeup: HoverWakeup::None,
            };
        }

        match self.phase {
            HoverPhase::Hidden => self.step_hidden(inside_image, now_ms),
            HoverPhase::Waiting { entered_ms } => {
                if !inside_image {
                    self.phase = HoverPhase::Hidden;
                    HoverFrame {
                        opacity: 0.0,
                        wakeup: HoverWakeup::None,
                    }
                } else {
                    let dwell_end = entered_ms.saturating_add(HOVER_DWELL_MS);
                    if now_ms < dwell_end {
                        HoverFrame {
                            opacity: 0.0,
                            wakeup: HoverWakeup::DwellUntil(dwell_end),
                        }
                    } else {
                        self.step_fade_in(dwell_end, 0.0, now_ms)
                    }
                }
            }
            HoverPhase::FadingIn {
                started_ms,
                start_opacity,
            } => {
                if inside_image {
                    self.step_fade_in(started_ms, start_opacity, now_ms)
                } else {
                    let current = fade_in_opacity(started_ms, start_opacity, now_ms);
                    if current <= 0.0 {
                        self.phase = HoverPhase::Hidden;
                        HoverFrame {
                            opacity: 0.0,
                            wakeup: HoverWakeup::None,
                        }
                    } else {
                        self.step_fade_out(now_ms, current, now_ms)
                    }
                }
            }
            HoverPhase::Visible => {
                if inside_image {
                    HoverFrame {
                        opacity: 1.0,
                        wakeup: HoverWakeup::None,
                    }
                } else {
                    self.step_fade_out(now_ms, 1.0, now_ms)
                }
            }
            HoverPhase::FadingOut {
                started_ms,
                start_opacity,
            } => {
                let current = fade_out_opacity(started_ms, start_opacity, now_ms);
                if current <= 0.0 {
                    self.step_hidden(inside_image, now_ms)
                } else if inside_image {
                    self.step_fade_in(now_ms, current, now_ms)
                } else {
                    self.step_fade_out(started_ms, start_opacity, now_ms)
                }
            }
        }
    }

    fn step_hidden(&mut self, inside_image: bool, now_ms: u64) -> HoverFrame {
        if inside_image {
            self.phase = HoverPhase::Waiting { entered_ms: now_ms };
            HoverFrame {
                opacity: 0.0,
                wakeup: HoverWakeup::DwellUntil(now_ms.saturating_add(HOVER_DWELL_MS)),
            }
        } else {
            self.phase = HoverPhase::Hidden;
            HoverFrame {
                opacity: 0.0,
                wakeup: HoverWakeup::None,
            }
        }
    }

    fn step_fade_in(&mut self, started_ms: u64, start_opacity: f32, now_ms: u64) -> HoverFrame {
        let clamped_start = start_opacity.clamp(0.0, 1.0);
        let remaining_ms = ((1.0 - clamped_start) * HOVER_FADE_IN_MS as f32).ceil() as u64;
        let end_ms = started_ms.saturating_add(remaining_ms);
        let opacity = fade_in_opacity(started_ms, clamped_start, now_ms);
        if now_ms >= end_ms || opacity >= 1.0 {
            self.phase = HoverPhase::Visible;
            HoverFrame {
                opacity: 1.0,
                wakeup: HoverWakeup::None,
            }
        } else {
            self.phase = HoverPhase::FadingIn {
                started_ms,
                start_opacity: clamped_start,
            };
            HoverFrame {
                opacity,
                wakeup: HoverWakeup::AnimateUntil(end_ms),
            }
        }
    }

    fn step_fade_out(&mut self, started_ms: u64, start_opacity: f32, now_ms: u64) -> HoverFrame {
        let clamped_start = start_opacity.clamp(0.0, 1.0);
        let remaining_ms = (clamped_start * HOVER_FADE_OUT_MS as f32).ceil() as u64;
        let end_ms = started_ms.saturating_add(remaining_ms);
        let opacity = fade_out_opacity(started_ms, clamped_start, now_ms);
        if now_ms >= end_ms || opacity <= 0.0 {
            self.phase = HoverPhase::Hidden;
            HoverFrame {
                opacity: 0.0,
                wakeup: HoverWakeup::None,
            }
        } else {
            self.phase = HoverPhase::FadingOut {
                started_ms,
                start_opacity: clamped_start,
            };
            HoverFrame {
                opacity,
                wakeup: HoverWakeup::AnimateUntil(end_ms),
            }
        }
    }
}

fn fade_in_opacity(started_ms: u64, start_opacity: f32, now_ms: u64) -> f32 {
    let elapsed = now_ms.saturating_sub(started_ms) as f32;
    (start_opacity.clamp(0.0, 1.0) + elapsed / HOVER_FADE_IN_MS as f32).min(1.0)
}

fn fade_out_opacity(started_ms: u64, start_opacity: f32, now_ms: u64) -> f32 {
    let elapsed = now_ms.saturating_sub(started_ms) as f32;
    (start_opacity.clamp(0.0, 1.0) - elapsed / HOVER_FADE_OUT_MS as f32).max(0.0)
}
