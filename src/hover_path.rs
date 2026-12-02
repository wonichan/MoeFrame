//! 悬停相对路径浮层纯逻辑：图库相对路径计算、单行智能省略与停留/淡入淡出状态机。
//!
//! 本模块不依赖任何 GUI 与操作系统 API，供正式相框与集成测试共用。

use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
enum PathRoot {
    DriveRooted(char),
    DriveRelative(char),
    Unc(String, String),
    RootedNoDrive,
    Relative,
}

#[derive(Clone, Debug)]
struct ParsedPath {
    root: PathRoot,
    segments: Vec<String>,
    raw_fallback: String,
}

fn is_drive_rooted(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

fn is_drive_prefixed(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn strip_windows_verbatim_prefix(replaced: &str) -> String {
    if let Some(rest) = replaced.strip_prefix("\\\\?\\") {
        let rest_bytes = rest.as_bytes();
        if rest_bytes.len() >= 4
            && rest_bytes[..3].eq_ignore_ascii_case(b"UNC")
            && rest_bytes[3] == b'\\'
        {
            return format!("\\\\{}", &rest[4..]);
        }
        return rest.to_owned();
    }
    replaced.to_owned()
}

fn resolve_segments<'a>(segments: impl Iterator<Item = &'a str>, min_keep: usize) -> Vec<String> {
    let mut stack: Vec<String> = Vec::new();
    for seg in segments {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if stack.len() > min_keep {
                stack.pop();
            }
        } else {
            stack.push(seg.to_owned());
        }
    }
    stack
}

fn parse_windows_path(path: &Path) -> Option<ParsedPath> {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let replaced = trimmed.replace('/', "\\");
    let cleaned = strip_windows_verbatim_prefix(&replaced);
    let bytes = cleaned.as_bytes();

    if let Some(unc_rest) = cleaned.strip_prefix("\\\\") {
        let segs = resolve_segments(unc_rest.split('\\'), 2);
        if segs.len() >= 2 {
            let root = PathRoot::Unc(segs[0].to_lowercase(), segs[1].to_lowercase());
            let tail = segs[2..].to_vec();
            return Some(ParsedPath {
                root,
                segments: tail,
                raw_fallback: trimmed.to_owned(),
            });
        }
        return Some(ParsedPath {
            root: PathRoot::Relative,
            segments: Vec::new(),
            raw_fallback: trimmed.to_owned(),
        });
    }

    if is_drive_rooted(bytes) {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let segs = resolve_segments(cleaned[3..].split('\\'), 0);
        return Some(ParsedPath {
            root: PathRoot::DriveRooted(drive),
            segments: segs,
            raw_fallback: trimmed.to_owned(),
        });
    }

    if is_drive_prefixed(bytes) {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let segs = resolve_segments(cleaned[2..].split('\\'), 0);
        return Some(ParsedPath {
            root: PathRoot::DriveRelative(drive),
            segments: segs,
            raw_fallback: trimmed.to_owned(),
        });
    }

    if let Some(rest) = cleaned.strip_prefix('\\') {
        let segs = resolve_segments(rest.split('\\'), 0);
        return Some(ParsedPath {
            root: PathRoot::RootedNoDrive,
            segments: segs,
            raw_fallback: trimmed.to_owned(),
        });
    }

    let segs = resolve_segments(cleaned.split('\\'), 0);
    Some(ParsedPath {
        root: PathRoot::Relative,
        segments: segs,
        raw_fallback: trimmed.to_owned(),
    })
}

/// 计算图片相对于图库根目录的显示路径：
/// 遵循 Windows 路径规范化口径（大小写不敏感、统一斜杠方向、兼容 `\\?\` 与 UNC 前缀、
/// 折叠 `.` / `..` 与冗余分隔符）剥离图库根前缀，以原生 `\` 拼接剩余子目录与完整文件名；
/// 位于图库根目录时输出纯文件名；根目录缺失或无法剥离前缀时回退纯文件名（兜底原路径文本）。
pub fn relative_display_path(library_root: Option<&Path>, image_path: &Path) -> String {
    let Some(image) = parse_windows_path(image_path) else {
        return image_path.to_string_lossy().into_owned();
    };

    if let Some(root_parsed) = library_root.and_then(parse_windows_path) {
        if image.root == root_parsed.root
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

    image.segments.last().cloned().unwrap_or(image.raw_fallback)
}

fn split_filename_stem_ext(filename: &str) -> (&str, &str) {
    match filename.rfind('.') {
        Some(dot) if dot > 0 => (&filename[..dot], &filename[dot..]),
        _ => (filename, ""),
    }
}

fn try_middle_elide_with_prefix<F>(
    prefix: &str,
    stem_chars: &[char],
    ext: &str,
    max_width: f32,
    measure: &mut F,
) -> Option<String>
where
    F: FnMut(&str) -> f32,
{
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
    if let Some(first) = stem_chars.first() {
        let candidate = format!("{prefix}{first}…{ext}");
        if measure(&candidate) <= max_width {
            return Some(candidate);
        }
    }
    None
}

/// 单行智能省略：
/// 1. 完整路径宽度不超过 `max_width` 时原样返回；
/// 2. 含目录层级时，保留末尾完整文件名（含扩展名）并从左侧逐级省略前置目录，
///    冠以 `…\`（如 `…\子目录\文件名.ext`，最窄退化至 `…\文件名.ext`）；
/// 3. 连 `…\文件名.ext`（或根目录纯文件名）仍超宽时，仅对文件名做中间省略，
///    保留扩展名与可见首尾字符（按 Unicode 字符边界安全切分）。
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
            try_middle_elide_with_prefix("…\\", &stem_chars, ext, max_width, &mut measure)
        {
            return found;
        }
    }
    if let Some(found) = try_middle_elide_with_prefix("", &stem_chars, ext, max_width, &mut measure)
    {
        return found;
    }

    if !ext.is_empty() {
        if has_dirs {
            let candidate = format!("…\\…{ext}");
            if measure(&candidate) <= max_width {
                return candidate;
            }
        }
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
