//! 图片文件整理操作（右键删除至回收站、移动至自定义目录、常用目录展示名消歧与路径去重）。
//!
//! 本模块不依赖 GUI，集中承接全部图片文件整理业务规则，并将与操作系统的交互收拢到
//! 单一最小 trait `ImageOpsHost`（仅含 3 个原语：移入回收站、询问同名冲突三选一、报错上报）。
//! 常用移动目录展示名与路径规范化去重函数采用独立轻量入参，不依赖 `config.rs`。

use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// 同名冲突确认框的三选一结果（关闭弹窗或按 Esc 视作 `Cancel`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictChoice {
    Overwrite,
    AutoRename,
    Cancel,
}

/// 图片文件操作种类（供错误上报与日志记录区分删除还是移动）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageOpKind {
    Delete,
    Move,
}

/// 失败上报载荷：宿主据此弹出系统错误框并写入应用日志。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageOpFailure {
    pub kind: ImageOpKind,
    pub source: PathBuf,
    pub destination: Option<PathBuf>,
    pub reason: String,
}

/// 与操作系统交互的单一最小原语接缝（仅含 3 个原语）：
/// 1. 静默移入回收站
/// 2. 询问同名冲突三选一
/// 3. 报错上报（弹窗 + 写日志）
pub trait ImageOpsHost {
    /// 将指定文件静默移入系统回收站；失败时返回可读原因。
    fn move_to_recycle_bin(&mut self, path: &Path) -> Result<(), String>;

    /// 目标文件已存在时向用户询问三选一处理方式。
    fn resolve_conflict(&mut self, source: &Path, existing_dest: &Path) -> ConflictChoice;

    /// 删除或移动失败时上报错误（宿主弹出系统错误框并记录应用日志）。
    fn report_error(&mut self, failure: &ImageOpFailure);
}

/// 移动图片成功路径的可观察结果（非错误分支）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveOutcome {
    /// 已成功移动到最终目标路径（含覆盖或自动重命名后的实际路径）。
    Moved { destination: PathBuf },
    /// 原图所在父目录与目标目录一致：不做文件移动，不从图库移除。
    AlreadyInTargetDir,
    /// 同名冲突确认框中用户选择取消：双方文件不变，不从图库移除。
    Cancelled,
}

/// 图片文件操作错误（失败时均已通过 `ImageOpsHost::report_error` 上报）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageOpError {
    /// 移入回收站失败。
    RecycleBinFailed(String),
    /// 目标目录不存在或不是目录（绝不自动创建）。
    TargetDirMissing(PathBuf),
    /// 源路径缺失有效文件名（防御边界）。
    InvalidSourcePath(PathBuf),
    /// 移动过程中的文件系统 IO 失败（已清理临时文件并保留源文件）。
    IoFailed(String),
}

impl fmt::Display for ImageOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageOpError::RecycleBinFailed(reason) => write!(f, "移入回收站失败：{reason}"),
            ImageOpError::TargetDirMissing(dir) => {
                write!(f, "目标目录不存在：{}", dir.display())
            }
            ImageOpError::InvalidSourcePath(path) => {
                write!(f, "源文件路径无效：{}", path.display())
            }
            ImageOpError::IoFailed(reason) => write!(f, "移动图片失败：{reason}"),
        }
    }
}

impl std::error::Error for ImageOpError {}

/// 移动文件的底层文件系统步骤接缝：生产路径走 `move_image` 的默认标准库实现；
/// 集成测试可通过 `move_image_with_backend` 稳定触发跨卷回退与任一步骤失败保底场景。
pub trait MoveFileBackend {
    fn rename_direct(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn copy_to_temp(&mut self, from: &Path, temp: &Path) -> io::Result<()> {
        copy_file_to_new_temp(from, temp)
    }

    fn commit_temp(&mut self, temp: &Path, to: &Path) -> io::Result<()> {
        fs::rename(temp, to)
    }

    fn remove_source(&mut self, source: &Path) -> io::Result<()> {
        fs::remove_file(source)
    }
}

struct StdMoveBackend;

impl MoveFileBackend for StdMoveBackend {}

/// 删除图片到回收站：调用宿主回收站原语；失败时上报错误并返回错误，不改动图库状态。
pub fn delete_image(source: &Path, host: &mut dyn ImageOpsHost) -> Result<(), ImageOpError> {
    match host.move_to_recycle_bin(source) {
        Ok(()) => Ok(()),
        Err(reason) => {
            host.report_error(&ImageOpFailure {
                kind: ImageOpKind::Delete,
                source: source.to_path_buf(),
                destination: None,
                reason: reason.clone(),
            });
            Err(ImageOpError::RecycleBinFailed(reason))
        }
    }
}

/// 移动图片到目标目录：校验目录存在（不自动创建）、原地检测、同名冲突三选一、
/// 优先原子重命名并在跨卷/跨设备错误时自动回退为「复制临时文件 → 到位替换 → 删除源文件」。
pub fn move_image(
    source: &Path,
    target_dir: &Path,
    host: &mut dyn ImageOpsHost,
) -> Result<MoveOutcome, ImageOpError> {
    move_image_with_backend(source, target_dir, host, &mut StdMoveBackend)
}

/// 使用自定义底层文件步骤执行移动：生产请调用 `move_image`；测试可借此稳定覆盖跨卷回退与失败保底。
pub fn move_image_with_backend(
    source: &Path,
    target_dir: &Path,
    host: &mut dyn ImageOpsHost,
    backend: &mut dyn MoveFileBackend,
) -> Result<MoveOutcome, ImageOpError> {
    if !target_dir.is_dir() {
        let err = ImageOpError::TargetDirMissing(target_dir.to_path_buf());
        host.report_error(&ImageOpFailure {
            kind: ImageOpKind::Move,
            source: source.to_path_buf(),
            destination: Some(target_dir.to_path_buf()),
            reason: err.to_string(),
        });
        return Err(err);
    }

    let Some(file_name) = source.file_name() else {
        let err = ImageOpError::InvalidSourcePath(source.to_path_buf());
        host.report_error(&ImageOpFailure {
            kind: ImageOpKind::Move,
            source: source.to_path_buf(),
            destination: Some(target_dir.to_path_buf()),
            reason: err.to_string(),
        });
        return Err(err);
    };

    if source
        .parent()
        .is_some_and(|parent| same_directory(parent, target_dir))
    {
        return Ok(MoveOutcome::AlreadyInTargetDir);
    }

    let initial_dest = target_dir.join(file_name);
    // 先校验源文件存在，避免源文件已缺失且目标目录恰有同名文件时多弹一次无意义的冲突确认框。
    if let Err(err) = fs::symlink_metadata(source) {
        let reason = err.to_string();
        host.report_error(&ImageOpFailure {
            kind: ImageOpKind::Move,
            source: source.to_path_buf(),
            destination: Some(initial_dest),
            reason: reason.clone(),
        });
        return Err(ImageOpError::IoFailed(reason));
    }

    let (final_dest, allow_overwrite) = if path_exists(&initial_dest) {
        match host.resolve_conflict(source, &initial_dest) {
            ConflictChoice::Cancel => return Ok(MoveOutcome::Cancelled),
            ConflictChoice::Overwrite => (initial_dest, true),
            ConflictChoice::AutoRename => (next_available_path(target_dir, file_name), false),
        }
    } else {
        (initial_dest, false)
    };

    if let Err(err) = execute_move(source, target_dir, &final_dest, allow_overwrite, backend) {
        let reason = err.to_string();
        host.report_error(&ImageOpFailure {
            kind: ImageOpKind::Move,
            source: source.to_path_buf(),
            destination: Some(final_dest),
            reason: reason.clone(),
        });
        return Err(ImageOpError::IoFailed(reason));
    }

    Ok(MoveOutcome::Moved {
        destination: final_dest,
    })
}

fn execute_move(
    source: &Path,
    target_dir: &Path,
    final_dest: &Path,
    allow_overwrite: bool,
    backend: &mut dyn MoveFileBackend,
) -> io::Result<()> {
    match backend.rename_direct(source, final_dest) {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device_error(&err) => {
            cross_volume_fallback(source, target_dir, final_dest, allow_overwrite, backend)
        }
        Err(err) => Err(err),
    }
}

fn cross_volume_fallback(
    source: &Path,
    target_dir: &Path,
    final_dest: &Path,
    allow_overwrite: bool,
    backend: &mut dyn MoveFileBackend,
) -> io::Result<()> {
    let temp_path = unique_temp_path(target_dir);

    if let Err(err) = backend.copy_to_temp(source, &temp_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    if let Err(err) = backend.commit_temp(&temp_path, final_dest) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    if let Err(err) = backend.remove_source(source) {
        // 非覆盖场景下删源失败：尽量清理刚落盘的新副本，避免留下孤立重复文件；
        // 覆盖场景不删目标文件，且源文件无论如何均保持完好。
        if !allow_overwrite {
            let _ = fs::remove_file(final_dest);
        }
        return Err(err);
    }

    Ok(())
}

fn copy_file_to_new_temp(from: &Path, temp: &Path) -> io::Result<()> {
    let mut src = fs::File::open(from)?;
    let mut dst = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)?;
    io::copy(&mut src, &mut dst)?;
    dst.sync_all()?;
    Ok(())
}

fn is_cross_device_error(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::CrossesDevices {
        return true;
    }
    // Windows ERROR_NOT_SAME_DEVICE = 17
    #[cfg(windows)]
    if err.raw_os_error() == Some(17) {
        return true;
    }
    false
}

fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn unique_temp_path(target_dir: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    loop {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = target_dir.join(format!(".moeframe-move-{pid}-{seq}.tmp"));
        if !path_exists(&candidate) {
            return candidate;
        }
    }
}

/// 在目标目录中按「原主名 (1).扩展名」「原主名 (2).扩展名」…顺序寻找首个不存在的路径
/// （无扩展名时为「原名 (1)」「原名 (2)」…）。
pub fn next_available_path(target_dir: &Path, file_name: &OsStr) -> PathBuf {
    let name_path = Path::new(file_name);
    let stem = name_path.file_stem().unwrap_or(file_name);
    let ext = name_path.extension();
    for n in 1u64.. {
        let mut candidate = OsString::from(stem);
        candidate.push(format!(" ({n})"));
        if let Some(ext) = ext {
            candidate.push(".");
            candidate.push(ext);
        }
        let path = target_dir.join(&candidate);
        if !path_exists(&path) {
            return path;
        }
    }
    unreachable!("u64 suffix space cannot be exhausted")
}

/// 比较两个目录路径是否指向同一目录：优先尝试系统规范化路径，再走纯路径规范化比较
/// （Windows 大小写不敏感、容忍斜杠方向、末尾分隔符与 `\\?\` 前缀差异）。
pub fn same_directory(a: &Path, b: &Path) -> bool {
    if let (Ok(ca), Ok(cb)) = (fs::canonicalize(a), fs::canonicalize(b)) {
        return normalize_path_key(&ca.to_string_lossy())
            == normalize_path_key(&cb.to_string_lossy());
    }
    normalize_path_key(&a.to_string_lossy()) == normalize_path_key(&b.to_string_lossy())
}

/// 路径规范化键：供 Windows 下大小写不敏感、容忍斜杠方向、冗余/末尾分隔符、
/// `.`/`..` 与 `\\?\` 前缀的路径比较与去重。
pub fn normalize_path_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let is_win = cfg!(windows) || is_windows_style_path(trimmed);
    if is_win {
        normalize_windows_path_key(trimmed)
    } else {
        normalize_unix_path_key(trimmed)
    }
}

/// 判断两条路径字符串在规范化口径下是否相等。
pub fn same_path(a: &str, b: &str) -> bool {
    normalize_path_key(a) == normalize_path_key(b)
}

/// 判断候选路径是否已包含在路径集合中（按规范化路径比较；空白路径恒返回 false）。
pub fn contains_normalized_path<'a, I>(paths: I, candidate: &str) -> bool
where
    I: IntoIterator<Item = &'a str>,
{
    let needle = normalize_path_key(candidate);
    if needle.is_empty() {
        return false;
    }
    paths
        .into_iter()
        .any(|existing| normalize_path_key(existing) == needle)
}

/// 按规范化路径去重（保留先出现的条目，跳过空路径）。
pub fn dedup_by_normalized_path<T>(items: Vec<T>, mut path_of: impl FnMut(&T) -> &str) -> Vec<T> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| {
            let key = normalize_path_key(path_of(item));
            !key.is_empty() && seen.insert(key)
        })
        .collect()
}

/// 常用移动目录的轻量视图（不依赖 `config.rs`，供展示名生成与消歧纯函数使用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveTargetRef<'a> {
    pub path: &'a str,
    pub alias: Option<&'a str>,
}

impl<'a> MoveTargetRef<'a> {
    pub const fn new(path: &'a str, alias: Option<&'a str>) -> Self {
        Self { path, alias }
    }
}

/// 生成常用移动目录在右键子菜单中的展示名列表（与入参等长同序）：
/// - 优先取去首尾空白后的非空别名；
/// - 无别名时取路径末尾文件夹名（根目录回退完整路径）；
/// - 两条及以上无别名条目的末尾文件夹名大小写不敏感相同时，自动附带上一级目录名消歧
///   （如 `父目录 / 文件夹名`）。
pub fn format_move_target_labels(targets: &[MoveTargetRef<'_>]) -> Vec<String> {
    enum EntryKind {
        Aliased(String),
        Unaliased {
            leaf: String,
            parent: Option<String>,
            fallback: String,
        },
        RootFallback(String),
    }

    let mut leaf_counts: HashMap<String, usize> = HashMap::new();
    let parsed: Vec<EntryKind> = targets
        .iter()
        .map(|entry| {
            if let Some(alias) = entry.alias.map(str::trim).filter(|s| !s.is_empty()) {
                return EntryKind::Aliased(alias.to_owned());
            }
            let (leaf, parent, fallback) = extract_folder_leaf_and_parent(entry.path);
            match leaf {
                Some(leaf) => {
                    *leaf_counts.entry(leaf.to_lowercase()).or_insert(0) += 1;
                    EntryKind::Unaliased {
                        leaf,
                        parent,
                        fallback,
                    }
                }
                None => EntryKind::RootFallback(fallback),
            }
        })
        .collect();

    parsed
        .into_iter()
        .map(|kind| match kind {
            EntryKind::Aliased(alias) => alias,
            EntryKind::RootFallback(fallback) => fallback,
            EntryKind::Unaliased {
                leaf,
                parent,
                fallback,
            } => {
                let duplicate = leaf_counts
                    .get(&leaf.to_lowercase())
                    .is_some_and(|&count| count >= 2);
                if duplicate {
                    match parent {
                        Some(parent) => format!("{parent} / {leaf}"),
                        None => fallback,
                    }
                } else {
                    leaf
                }
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WindowsPathRoot {
    DriveRooted(char),
    DriveRelative(char),
    Unc { server: String, share: String },
    UncIncomplete(Option<String>),
    RootedNoDrive,
    Relative,
}

impl WindowsPathRoot {
    pub(crate) fn same_ignore_case(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::DriveRooted(a), Self::DriveRooted(b))
            | (Self::DriveRelative(a), Self::DriveRelative(b)) => a.eq_ignore_ascii_case(b),
            (
                Self::Unc {
                    server: s1,
                    share: h1,
                },
                Self::Unc {
                    server: s2,
                    share: h2,
                },
            ) => s1.to_lowercase() == s2.to_lowercase() && h1.to_lowercase() == h2.to_lowercase(),
            (Self::RootedNoDrive, Self::RootedNoDrive) | (Self::Relative, Self::Relative) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedWindowsPath {
    pub(crate) root: WindowsPathRoot,
    pub(crate) segments: Vec<String>,
    pub(crate) trimmed_raw: String,
}

fn is_drive_rooted(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

fn is_drive_prefixed(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn is_windows_style_path(s: &str) -> bool {
    is_drive_prefixed(s.as_bytes()) || s.starts_with("\\\\") || s.starts_with("//")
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

/// 按 Windows 路径规则解析路径根、规范化路径段（保留各段原始大小写）与去空白原串。
pub(crate) fn parse_windows_path(raw: &str) -> Option<ParsedWindowsPath> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let replaced = trimmed.replace('/', "\\");
    let cleaned = strip_windows_verbatim_prefix(&replaced);
    let bytes = cleaned.as_bytes();

    if let Some(unc_rest) = cleaned.strip_prefix("\\\\") {
        // UNC 路径：前两段为 server 与 share，不能被 `..` 弹出。
        let segs = resolve_segments(unc_rest.split('\\'), 2);
        let mut iter = segs.into_iter();
        return match (iter.next(), iter.next()) {
            (Some(server), Some(share)) => Some(ParsedWindowsPath {
                root: WindowsPathRoot::Unc { server, share },
                segments: iter.collect(),
                trimmed_raw: trimmed.to_owned(),
            }),
            (first, None) => Some(ParsedWindowsPath {
                root: WindowsPathRoot::UncIncomplete(first),
                segments: Vec::new(),
                trimmed_raw: trimmed.to_owned(),
            }),
            (None, Some(_)) => unreachable!(),
        };
    }

    if is_drive_rooted(bytes) {
        let drive = bytes[0] as char;
        let segs = resolve_segments(cleaned[3..].split('\\'), 0);
        return Some(ParsedWindowsPath {
            root: WindowsPathRoot::DriveRooted(drive),
            segments: segs,
            trimmed_raw: trimmed.to_owned(),
        });
    }

    if is_drive_prefixed(bytes) {
        let drive = bytes[0] as char;
        let segs = resolve_segments(cleaned[2..].split('\\'), 0);
        return Some(ParsedWindowsPath {
            root: WindowsPathRoot::DriveRelative(drive),
            segments: segs,
            trimmed_raw: trimmed.to_owned(),
        });
    }

    if let Some(rest) = cleaned.strip_prefix('\\') {
        let segs = resolve_segments(rest.split('\\'), 0);
        return Some(ParsedWindowsPath {
            root: WindowsPathRoot::RootedNoDrive,
            segments: segs,
            trimmed_raw: trimmed.to_owned(),
        });
    }

    let segs = resolve_segments(cleaned.split('\\'), 0);
    Some(ParsedWindowsPath {
        root: WindowsPathRoot::Relative,
        segments: segs,
        trimmed_raw: trimmed.to_owned(),
    })
}

fn normalize_windows_path_key(trimmed: &str) -> String {
    let Some(parsed) = parse_windows_path(trimmed) else {
        return String::new();
    };
    match parsed.root {
        WindowsPathRoot::Unc { server, share } => {
            if parsed.segments.is_empty() {
                format!("\\\\{server}\\{share}").to_lowercase()
            } else {
                format!("\\\\{server}\\{share}\\{}", parsed.segments.join("\\")).to_lowercase()
            }
        }
        WindowsPathRoot::UncIncomplete(server) => server
            .map_or_else(|| "\\\\".to_owned(), |s| format!("\\\\{s}"))
            .to_lowercase(),
        WindowsPathRoot::DriveRooted(drive) => {
            let drive = drive.to_ascii_lowercase();
            if parsed.segments.is_empty() {
                format!("{drive}:\\")
            } else {
                format!("{drive}:\\{}", parsed.segments.join("\\")).to_lowercase()
            }
        }
        WindowsPathRoot::DriveRelative(drive) => {
            let drive = drive.to_ascii_lowercase();
            format!("{drive}:{}", parsed.segments.join("\\")).to_lowercase()
        }
        WindowsPathRoot::RootedNoDrive | WindowsPathRoot::Relative => {
            parsed.segments.join("\\").to_lowercase()
        }
    }
}

fn normalize_unix_path_key(trimmed: &str) -> String {
    let absolute = trimmed.starts_with('/');
    let segs = resolve_segments(trimmed.split('/'), 0);
    if absolute {
        if segs.is_empty() {
            "/".to_owned()
        } else {
            format!("/{}", segs.join("/"))
        }
    } else {
        segs.join("/")
    }
}

fn leaf_and_parent(
    segments: &[String],
    root_parent: Option<String>,
) -> (Option<String>, Option<String>) {
    let Some(leaf) = segments.last().cloned() else {
        return (None, None);
    };
    let parent = if segments.len() >= 2 {
        Some(segments[segments.len() - 2].clone())
    } else {
        root_parent
    };
    (Some(leaf), parent)
}

/// 提取路径的末尾文件夹名与上一级目录名（保留原始大小写）；
/// 根目录或无有效文件夹名时返回 `(None, None, fallback)`。
fn extract_folder_leaf_and_parent(raw: &str) -> (Option<String>, Option<String>, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None, String::new());
    }

    let is_win = cfg!(windows) || is_windows_style_path(trimmed);
    if is_win {
        let Some(parsed) = parse_windows_path(trimmed) else {
            return (None, None, String::new());
        };
        return match parsed.root {
            WindowsPathRoot::Unc { server, share } => {
                if parsed.segments.is_empty() {
                    // UNC 根目录（\\server\share）无下级文件夹，回退完整路径。
                    return (None, None, format!("\\\\{server}\\{share}"));
                }
                let fallback = format!("\\\\{server}\\{share}\\{}", parsed.segments.join("\\"));
                let (leaf, parent) = leaf_and_parent(&parsed.segments, Some(share));
                (leaf, parent, fallback)
            }
            WindowsPathRoot::UncIncomplete(server) => {
                let fallback = server.map_or_else(|| "\\\\".to_owned(), |s| format!("\\\\{s}"));
                (None, None, fallback)
            }
            WindowsPathRoot::DriveRooted(drive) => {
                let drive = format!("{drive}:");
                if parsed.segments.is_empty() {
                    return (None, None, format!("{drive}\\"));
                }
                let fallback = format!("{drive}\\{}", parsed.segments.join("\\"));
                let (leaf, parent) = leaf_and_parent(&parsed.segments, Some(drive));
                (leaf, parent, fallback)
            }
            WindowsPathRoot::DriveRelative(drive) => {
                let drive = format!("{drive}:");
                if parsed.segments.is_empty() {
                    return (None, None, drive);
                }
                let fallback = format!("{drive}{}", parsed.segments.join("\\"));
                let (leaf, parent) = leaf_and_parent(&parsed.segments, Some(drive));
                (leaf, parent, fallback)
            }
            WindowsPathRoot::RootedNoDrive | WindowsPathRoot::Relative => {
                if parsed.segments.is_empty() {
                    return (None, None, parsed.trimmed_raw);
                }
                let fallback = parsed.segments.join("\\");
                let (leaf, parent) = leaf_and_parent(&parsed.segments, None);
                (leaf, parent, fallback)
            }
        };
    }

    let absolute = trimmed.starts_with('/');
    let segs = resolve_segments(trimmed.split('/'), 0);
    if segs.is_empty() {
        return (
            None,
            None,
            if absolute {
                "/".to_owned()
            } else {
                trimmed.to_owned()
            },
        );
    }
    let fallback = if absolute {
        format!("/{}", segs.join("/"))
    } else {
        segs.join("/")
    };
    let (leaf, parent) = leaf_and_parent(&segs, absolute.then(|| "/".to_owned()));
    (leaf, parent, fallback)
}
