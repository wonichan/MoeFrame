//! 宿主图片整理动作：Windows 原生壳层/对话框适配、轻提示状态与删除/移动编排。
//!
//! 业务规则全部在共享库 `moe_frame::image_ops`；本模块只提供最薄的 Windows
//! `ImageOpsHost` 实现（`SHFileOperationW` 移入回收站、`TaskDialogIndirect`
//! 三选一同名冲突框、`MessageBoxW` + `moe_frame.log` 错误上报）与宿主编排。

use super::*;
use moe_frame::{
    config::{append_move_target, move_target_path_eq},
    image_ops::{
        delete_image, format_move_target_labels, move_image, ConflictChoice, ImageOpFailure,
        ImageOpKind, ImageOpsHost, MoveOutcome, MoveTargetRef,
    },
};
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path, time::Instant};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::{
            TaskDialogIndirect, TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
            TD_WARNING_ICON,
        },
        Shell::{
            SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
            FO_DELETE, SHFILEOPSTRUCTW,
        },
        WindowsAndMessaging::{MessageBoxW, IDCANCEL, MB_ICONERROR, MB_OK},
    },
};

/// 轻提示默认持续时长（毫秒，约 1.5 秒）。
pub(crate) const TOAST_DURATION_MS: u64 = 1_500;

/// 相框画面区域底部短暂轻提示。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Toast {
    pub(crate) text: String,
    pub(crate) until_ms: u64,
}

/// 右键菜单触发的图片整理动作：点击瞬间已锁定当时核心已提交显示的图片路径。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MenuImageAction {
    Delete {
        path: PathBuf,
    },
    MoveToSaved {
        path: PathBuf,
        target_dir: PathBuf,
        target_label: String,
    },
    MoveToPicked {
        path: PathBuf,
    },
}

const BTN_OVERWRITE: i32 = 1001;
const BTN_AUTO_RENAME: i32 = 1002;
const BTN_CANCEL: i32 = IDCANCEL;

struct Win32ImageOpsHost {
    hwnd: isize,
    log_path: Option<PathBuf>,
}

impl Win32ImageOpsHost {
    fn new(hwnd: isize, log_path: Option<PathBuf>) -> Self {
        Self { hwnd, log_path }
    }
}

impl ImageOpsHost for Win32ImageOpsHost {
    fn move_to_recycle_bin(&mut self, path: &Path) -> Result<(), String> {
        let wide_from = prepare_shell_delete_path(path)?;
        // SAFETY: `SHFILEOPSTRUCTW` 经零初始化，只借用本调用期内有效且双 NUL 结尾的
        // `wide_from` 缓冲；`hwnd` 为本进程相框窗句柄（或 0）。
        let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
        op.hwnd = self.hwnd as HWND;
        op.wFunc = FO_DELETE;
        op.pFrom = wide_from.as_ptr();
        op.pTo = std::ptr::null();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
        let code = unsafe { SHFileOperationW(&mut op) };
        if code != 0 {
            return Err(format!("系统回收站操作失败（错误码 0x{code:X}）"));
        }
        if op.fAnyOperationsAborted != 0 {
            return Err("回收站删除操作被系统中止".to_owned());
        }
        Ok(())
    }

    fn resolve_conflict(&mut self, _source: &Path, existing_dest: &Path) -> ConflictChoice {
        let file_name = existing_dest
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| existing_dest.display().to_string());
        let target_dir = existing_dest
            .parent()
            .map(|dir| dir.display().to_string())
            .unwrap_or_default();

        let title = to_wide_null("同名文件冲突");
        let main_instruction = to_wide_null("目标目录已存在同名文件");
        let content = to_wide_null(&format!(
            "文件：{file_name}\n目标目录：{target_dir}\n\n请选择处理方式："
        ));
        let overwrite_label = to_wide_null("覆盖");
        let rename_label = to_wide_null("自动重命名");
        let cancel_label = to_wide_null("取消");

        let buttons = [
            TASKDIALOG_BUTTON {
                nButtonID: BTN_OVERWRITE,
                pszButtonText: overwrite_label.as_ptr(),
            },
            TASKDIALOG_BUTTON {
                nButtonID: BTN_AUTO_RENAME,
                pszButtonText: rename_label.as_ptr(),
            },
            TASKDIALOG_BUTTON {
                nButtonID: BTN_CANCEL,
                pszButtonText: cancel_label.as_ptr(),
            },
        ];

        // SAFETY: 所有 UTF-16 字符串缓冲与 `buttons` 数组均存活至 `TaskDialogIndirect`
        // 返回之后；`cbSize` 设为结构体精确字节数，ComCtl32 v6 manifest 已由 build.rs 嵌入。
        let mut config: TASKDIALOGCONFIG = unsafe { std::mem::zeroed() };
        config.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
        config.hwndParent = self.hwnd as HWND;
        config.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION;
        config.pszWindowTitle = title.as_ptr();
        config.Anonymous1.pszMainIcon = TD_WARNING_ICON;
        config.pszMainInstruction = main_instruction.as_ptr();
        config.pszContent = content.as_ptr();
        config.cButtons = buttons.len() as u32;
        config.pButtons = buttons.as_ptr();
        config.nDefaultButton = BTN_CANCEL;

        let mut pressed = 0i32;
        let hr = unsafe {
            TaskDialogIndirect(
                &config,
                &mut pressed,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if hr < 0 {
            return ConflictChoice::Cancel;
        }
        match pressed {
            BTN_OVERWRITE => ConflictChoice::Overwrite,
            BTN_AUTO_RENAME => ConflictChoice::AutoRename,
            _ => ConflictChoice::Cancel,
        }
    }

    fn report_error(&mut self, failure: &ImageOpFailure) {
        append_image_op_error_log(self.log_path.as_deref(), failure);

        let title = match failure.kind {
            ImageOpKind::Delete => "删除图片失败",
            ImageOpKind::Move => "移动图片失败",
        };
        let mut body = format!("源文件：{}\n", failure.source.display());
        if let Some(dest) = &failure.destination {
            body.push_str(&format!("目标路径：{}\n", dest.display()));
        }
        body.push_str(&format!("失败原因：{}", failure.reason));

        let wide_title = to_wide_null(title);
        let wide_body = to_wide_null(&body);
        // SAFETY: `wide_title` 与 `wide_body` 均以 NUL 结尾且在本调用期间保持有效。
        unsafe {
            MessageBoxW(
                self.hwnd as HWND,
                wide_body.as_ptr(),
                wide_title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn to_wide_null(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn eq_ascii_u16(unit: u16, expected: u8) -> bool {
    u8::try_from(unit).is_ok_and(|byte| byte.eq_ignore_ascii_case(&expected))
}

/// 将任意路径转为 `SHFileOperationW` 可接受的绝对路径双 NUL UTF-16 缓冲：
/// - 转为绝对路径（防止相对路径使 `FOF_ALLOWUNDO` 静默退化为永久删除）；
/// - 剥离 `\\?\` 前缀并将 `\\?\UNC\` 还原为 `\\`（Shell API 拒绝扩展长度前缀）；
/// - 拒绝包含内部 NUL 的非法路径，并在末尾追加两个 `0u16`。
fn prepare_shell_delete_path(path: &Path) -> Result<Vec<u16>, String> {
    let abs = std::path::absolute(path).map_err(|err| format!("无法解析绝对路径：{err}"))?;
    let mut wide: Vec<u16> = abs.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err("文件路径包含非法空字符".to_owned());
    }
    const VERBATIM_PREFIX: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    if wide.starts_with(&VERBATIM_PREFIX) {
        let rest = &wide[4..];
        let is_unc = rest.len() >= 4
            && eq_ascii_u16(rest[0], b'u')
            && eq_ascii_u16(rest[1], b'n')
            && eq_ascii_u16(rest[2], b'c')
            && rest[3] == b'\\' as u16;
        wide = if is_unc {
            let mut unc = Vec::with_capacity(rest.len().saturating_sub(2));
            unc.push(b'\\' as u16);
            unc.push(b'\\' as u16);
            unc.extend_from_slice(&rest[4..]);
            unc
        } else {
            rest.to_vec()
        };
    }
    if wide.is_empty() {
        return Err("文件路径为空".to_owned());
    }
    wide.push(0);
    wide.push(0);
    Ok(wide)
}

fn append_image_op_error_log(log_path: Option<&Path>, failure: &ImageOpFailure) {
    let Some(path) = log_path else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let op_name = match failure.kind {
        ImageOpKind::Delete => "delete",
        ImageOpKind::Move => "move",
    };
    let dest = failure
        .destination
        .as_ref()
        .map(|dest| dest.display().to_string())
        .unwrap_or_else(|| "-".to_owned());
    let reason = failure.reason.replace(['\r', '\n'], " ");
    let _ = writeln!(
        file,
        "[image-op] unix_ms={unix_ms} pid={} op={op_name} src=\"{}\" dst=\"{}\" reason=\"{reason}\"",
        std::process::id(),
        failure.source.display(),
        dest,
    );
}

fn resolve_target_display_label(targets: &[MoveTarget], target_path: &str) -> String {
    let refs: Vec<MoveTargetRef<'_>> = targets
        .iter()
        .map(|target| MoveTargetRef::new(&target.path, target.alias.as_deref()))
        .collect();
    let labels = format_move_target_labels(&refs);
    if let Some(index) = targets
        .iter()
        .position(|target| move_target_path_eq(&target.path, target_path))
    {
        if let Some(label) = labels.get(index) {
            return label.clone();
        }
    }
    let fallback = format_move_target_labels(&[MoveTargetRef::new(target_path, None)]);
    fallback
        .into_iter()
        .next()
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| target_path.to_owned())
}

impl FrameApp {
    /// 设置底部短暂轻提示（默认持续 1.5 秒）。
    pub(crate) fn show_toast(&mut self, text: impl Into<String>, now_ms: u64) {
        self.toast = Some(Toast {
            text: text.into(),
            until_ms: now_ms.saturating_add(TOAST_DURATION_MS),
        });
    }

    /// 在画面区域 `image_rect` 底部居中绘制半透明圆角轻提示，严格裁剪在 `image_rect`
    /// 内，确保在极简、内置画框与自定义相框图三种外观下均清晰可读且绝不溢出。
    pub(crate) fn paint_toast(&self, painter: &egui::Painter, image_rect: egui::Rect) {
        let Some(toast) = &self.toast else {
            return;
        };
        if image_rect.width() < 24.0 || image_rect.height() < 24.0 {
            return;
        }
        let margin = 12.0_f32
            .min(image_rect.width() * 0.08)
            .min(image_rect.height() * 0.08);
        let pad_x = 12.0;
        let pad_y = 6.0;
        let max_bg_w = (image_rect.width() - margin * 2.0).max(1.0);
        let max_text_w = (max_bg_w - pad_x * 2.0).max(1.0);
        let text_color = egui::Color32::from_rgb(245, 245, 245);
        let galley = painter.layout(
            toast.text.clone(),
            egui::FontId::proportional(13.5),
            text_color,
            max_text_w,
        );
        let text_size = galley.size();
        let bg_w = (text_size.x + pad_x * 2.0).min(max_bg_w);
        let bg_h = (text_size.y + pad_y * 2.0).min((image_rect.height() - margin * 2.0).max(1.0));
        let center_x = image_rect.center().x;
        let bottom_y = image_rect.bottom() - margin;
        let bg_rect = egui::Rect::from_min_max(
            egui::pos2(center_x - bg_w * 0.5, bottom_y - bg_h),
            egui::pos2(center_x + bg_w * 0.5, bottom_y),
        )
        .intersect(image_rect);
        let clipped = painter.with_clip_rect(image_rect);
        clipped.rect_filled(
            bg_rect,
            egui::CornerRadius::same(8),
            egui::Color32::from_rgba_unmultiplied(18, 18, 22, 210),
        );
        clipped.rect_stroke(
            bg_rect,
            egui::CornerRadius::same(8),
            egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            ),
            egui::StrokeKind::Inside,
        );
        let text_pos = egui::pos2(
            bg_rect.center().x - text_size.x * 0.5,
            bg_rect.center().y - text_size.y * 0.5,
        );
        clipped.galley(text_pos, galley, text_color);
    }

    fn image_op_log_path(&self) -> Option<PathBuf> {
        self.sync
            .config_path()
            .parent()
            .map(|dir| dir.join("moe_frame.log"))
            .or_else(|| app_directory().map(|dir| dir.join("moe_frame.log")))
    }

    /// 执行右键菜单锁定的删除或移动操作：弹窗与文件操作期间挂起自动轮播，
    /// 防止轮播切走目标图；操作完成后按结果回写核心、更新常用目录并显示轻提示。
    pub(crate) fn execute_menu_image_action(
        &mut self,
        ctx: &egui::Context,
        action: MenuImageAction,
        now: u64,
    ) {
        let was_resizing = self.native_gesture == Some(NativeGesture::Resize);
        self.core.set_autoplay_deferred(true);
        let started = Instant::now();
        let mut host = Win32ImageOpsHost::new(self.hwnd, self.image_op_log_path());

        match action {
            MenuImageAction::Delete { path } => {
                if delete_image(&path, &mut host).is_ok() {
                    let toast_now = now.saturating_add(started.elapsed().as_millis() as u64);
                    self.apply_image_removed(ctx, path);
                    self.show_toast("已移入回收站", toast_now);
                    ctx.request_repaint();
                }
            }
            MenuImageAction::MoveToSaved {
                path,
                target_dir,
                target_label,
            } => match move_image(&path, &target_dir, &mut host) {
                Ok(MoveOutcome::Moved { .. }) => {
                    let toast_now = now.saturating_add(started.elapsed().as_millis() as u64);
                    self.apply_image_removed(ctx, path);
                    self.show_toast(format!("已移动到 {target_label}"), toast_now);
                    ctx.request_repaint();
                }
                Ok(MoveOutcome::AlreadyInTargetDir) => {
                    let toast_now = now.saturating_add(started.elapsed().as_millis() as u64);
                    self.show_toast("图片已在目标目录中", toast_now);
                    ctx.request_repaint();
                }
                Ok(MoveOutcome::Cancelled) | Err(_) => {}
            },
            MenuImageAction::MoveToPicked { path } => {
                let picked = rfd::FileDialog::new()
                    .set_title("选择移动目标目录")
                    .pick_folder();
                if let Some(target_dir) = picked {
                    match move_image(&path, &target_dir, &mut host) {
                        Ok(MoveOutcome::Moved { .. }) => {
                            let target_text = target_dir.to_string_lossy().into_owned();
                            if append_move_target(&mut self.move_targets, &target_text, None) {
                                self.sync.save_move_targets(&self.move_targets);
                            }
                            let label =
                                resolve_target_display_label(&self.move_targets, &target_text);
                            let toast_now =
                                now.saturating_add(started.elapsed().as_millis() as u64);
                            self.apply_image_removed(ctx, path);
                            self.show_toast(format!("已移动到 {label}"), toast_now);
                            ctx.request_repaint();
                        }
                        Ok(MoveOutcome::AlreadyInTargetDir) => {
                            let toast_now =
                                now.saturating_add(started.elapsed().as_millis() as u64);
                            self.show_toast("图片已在目标目录中", toast_now);
                            ctx.request_repaint();
                        }
                        Ok(MoveOutcome::Cancelled) | Err(_) => {}
                    }
                }
            }
        }

        self.core.set_autoplay_deferred(was_resizing);
    }

    /// 消费核心 `Intent::ImageRemoved`：同步清理失效的在飞转场/自动轮播暂存，
    /// 并在回到 `View::Empty` 时彻底清空纹理与显示管线。
    pub(crate) fn apply_image_removed(&mut self, ctx: &egui::Context, path: PathBuf) {
        let effects = self.core.handle(Intent::ImageRemoved { path });
        let loading_replacement = effects
            .iter()
            .any(|effect| matches!(effect, Effect::Load { .. }));
        let became_empty = self.core.view() == View::Empty && !loading_replacement;
        if loading_replacement || became_empty {
            self.pipeline.invalidate();
            self.incoming = None;
            self.transition = None;
            self.clear_held_autoplay();
            self.pipeline.drop_incoming();
        }
        self.dispatch(ctx, effects);
        if became_empty {
            self.texture = None;
            self.incoming = None;
            self.transition = None;
            self.held_autoplay = None;
            self.pipeline.invalidate();
            self.pipeline.drop_incoming();
            self.pipeline.clear_current();
            self.geometry.set_image_aspect(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_wide(wide: &[u16]) -> String {
        String::from_utf16_lossy(wide)
    }

    #[test]
    fn prepare_shell_delete_path_strips_verbatim_prefixes_and_double_null_terminates() {
        let local = prepare_shell_delete_path(Path::new(r"\\?\C:\Photos\cat.png")).unwrap();
        assert!(local.ends_with(&[0, 0]));
        assert_eq!(from_wide(&local[..local.len() - 2]), r"C:\Photos\cat.png");

        let unc = prepare_shell_delete_path(Path::new(r"\\?\UNC\nas\share\a.jpg")).unwrap();
        assert!(unc.ends_with(&[0, 0]));
        assert_eq!(from_wide(&unc[..unc.len() - 2]), r"\\nas\share\a.jpg");

        let normal = prepare_shell_delete_path(Path::new(r"D:\Gallery\pic.png")).unwrap();
        assert!(normal.ends_with(&[0, 0]));
        assert_eq!(
            from_wide(&normal[..normal.len() - 2]),
            r"D:\Gallery\pic.png"
        );
    }

    #[test]
    fn prepare_shell_delete_path_rejects_embedded_nul() {
        let bad = Path::new("C:\\Photos\\bad\0name.png");
        assert!(prepare_shell_delete_path(bad).is_err());
    }
}
