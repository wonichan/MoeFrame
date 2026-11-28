//! 图片文件整理操作集成测试：使用真实临时目录 + 注入模拟外部交互原语，
//! 验证回收站删除、目录校验、原地判定、同名冲突三选一、跨卷回退与失败保底、
//! 常用目录展示名消歧与路径规范化去重。

use moe_frame::image_ops::{
    contains_normalized_path, dedup_by_normalized_path, delete_image, format_move_target_labels,
    move_image, move_image_with_backend, next_available_path, normalize_path_key, same_directory,
    same_path, ConflictChoice, ImageOpError, ImageOpFailure, ImageOpKind, ImageOpsHost,
    MoveFileBackend, MoveOutcome, MoveTargetRef,
};
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moeframe-image-ops-{tag}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct MockHost {
    recycle_result: Result<(), String>,
    conflict_choice: ConflictChoice,
    recycled_paths: Vec<PathBuf>,
    conflict_calls: Vec<(PathBuf, PathBuf)>,
    errors: Vec<ImageOpFailure>,
}

impl MockHost {
    fn new() -> Self {
        Self {
            recycle_result: Ok(()),
            conflict_choice: ConflictChoice::Cancel,
            recycled_paths: Vec::new(),
            conflict_calls: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn with_recycle_err(reason: &str) -> Self {
        Self {
            recycle_result: Err(reason.to_owned()),
            ..Self::new()
        }
    }

    fn with_conflict(choice: ConflictChoice) -> Self {
        Self {
            conflict_choice: choice,
            ..Self::new()
        }
    }
}

impl ImageOpsHost for MockHost {
    fn move_to_recycle_bin(&mut self, path: &Path) -> Result<(), String> {
        self.recycled_paths.push(path.to_path_buf());
        self.recycle_result.clone()
    }

    fn resolve_conflict(&mut self, source: &Path, existing_dest: &Path) -> ConflictChoice {
        self.conflict_calls
            .push((source.to_path_buf(), existing_dest.to_path_buf()));
        self.conflict_choice
    }

    fn report_error(&mut self, failure: &ImageOpFailure) {
        self.errors.push(failure.clone());
    }
}

/// 强制 `rename_direct` 返回跨卷错误，以稳定触发并测试「复制临时文件 → 替换到位 → 删除源文件」路径。
struct CrossVolumeBackend {
    fail_copy_after_partial_write: bool,
    fail_commit: bool,
    fail_remove_source: bool,
    rename_called: bool,
    copy_called: bool,
    commit_called: bool,
    remove_called: bool,
}

impl CrossVolumeBackend {
    fn succeed() -> Self {
        Self {
            fail_copy_after_partial_write: false,
            fail_commit: false,
            fail_remove_source: false,
            rename_called: false,
            copy_called: false,
            commit_called: false,
            remove_called: false,
        }
    }
}

impl MoveFileBackend for CrossVolumeBackend {
    fn rename_direct(&mut self, _from: &Path, _to: &Path) -> io::Result<()> {
        self.rename_called = true;
        Err(io::Error::new(
            io::ErrorKind::CrossesDevices,
            "simulated cross-volume rename error",
        ))
    }

    fn copy_to_temp(&mut self, from: &Path, temp: &Path) -> io::Result<()> {
        self.copy_called = true;
        if self.fail_copy_after_partial_write {
            fs::write(temp, b"partial-junk")?;
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "simulated disk full during copy",
            ));
        }
        let data = fs::read(from)?;
        fs::write(temp, data)?;
        Ok(())
    }

    fn commit_temp(&mut self, temp: &Path, to: &Path) -> io::Result<()> {
        self.commit_called = true;
        if self.fail_commit {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "simulated destination locked",
            ));
        }
        fs::rename(temp, to)
    }

    fn remove_source(&mut self, source: &Path) -> io::Result<()> {
        self.remove_called = true;
        if self.fail_remove_source {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "simulated source locked on delete",
            ));
        }
        fs::remove_file(source)
    }
}

fn dir_has_temp_files(dir: &Path) -> bool {
    fs::read_dir(dir)
        .expect("read target dir")
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".moeframe-move-")
        })
}

// ---------- 删除到回收站 ----------

#[test]
fn delete_image_succeeds_without_reporting_error() {
    let dir = TempDir::new("del-ok");
    let src = dir.path().join("cat.png");
    fs::write(&src, b"image-bytes").unwrap();
    let mut host = MockHost::new();

    assert_eq!(delete_image(&src, &mut host), Ok(()));
    assert_eq!(host.recycled_paths, vec![src]);
    assert!(host.errors.is_empty());
}

#[test]
fn delete_image_failure_reports_error_and_preserves_file() {
    let dir = TempDir::new("del-err");
    let src = dir.path().join("locked.png");
    fs::write(&src, b"precious").unwrap();
    let mut host = MockHost::with_recycle_err("文件被其他程序占用");

    assert_eq!(
        delete_image(&src, &mut host),
        Err(ImageOpError::RecycleBinFailed(
            "文件被其他程序占用".to_owned()
        ))
    );
    assert_eq!(
        host.errors,
        vec![ImageOpFailure {
            kind: ImageOpKind::Delete,
            source: src.clone(),
            destination: None,
            reason: "文件被其他程序占用".to_owned(),
        }]
    );
    assert_eq!(fs::read(&src).unwrap(), b"precious");
}

// ---------- 移动图片：基础、校验与原地判定 ----------

#[test]
fn move_image_succeeds_to_another_directory() {
    let root = TempDir::new("move-ok");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();
    let src = src_dir.join("hero.png");
    fs::write(&src, b"hero-data").unwrap();

    let mut host = MockHost::new();
    let result = move_image(&src, &dst_dir, &mut host);
    let expected_dest = dst_dir.join("hero.png");
    assert_eq!(
        result,
        Ok(MoveOutcome::Moved {
            destination: expected_dest.clone()
        })
    );
    assert!(!src.exists());
    assert_eq!(fs::read(&expected_dest).unwrap(), b"hero-data");
    assert!(host.conflict_calls.is_empty());
    assert!(host.errors.is_empty());
}

#[test]
fn move_image_to_missing_directory_never_creates_it_and_reports_error() {
    let root = TempDir::new("move-missing-dir");
    let src_dir = root.path().join("src");
    let missing_dir = root.path().join("unplugged_drive_folder");
    fs::create_dir_all(&src_dir).unwrap();
    let src = src_dir.join("stay.png");
    fs::write(&src, b"stay-data").unwrap();

    let mut host = MockHost::new();
    let err = move_image(&src, &missing_dir, &mut host);
    assert_eq!(
        err,
        Err(ImageOpError::TargetDirMissing(missing_dir.clone()))
    );
    // 绝不自动创建目录，且保留源文件并上报错误。
    assert!(!missing_dir.exists());
    assert_eq!(fs::read(&src).unwrap(), b"stay-data");
    assert_eq!(host.errors.len(), 1);
    assert_eq!(host.errors[0].kind, ImageOpKind::Move);
    assert_eq!(host.errors[0].source, src);
    assert_eq!(host.errors[0].destination, Some(missing_dir));
}

#[test]
fn move_image_to_file_instead_of_directory_reports_target_missing() {
    let root = TempDir::new("move-target-file");
    let src = root.path().join("a.png");
    let not_a_dir = root.path().join("not_a_dir.txt");
    fs::write(&src, b"a").unwrap();
    fs::write(&not_a_dir, b"text").unwrap();

    let mut host = MockHost::new();
    assert_eq!(
        move_image(&src, &not_a_dir, &mut host),
        Err(ImageOpError::TargetDirMissing(not_a_dir.clone()))
    );
    assert_eq!(fs::read(&src).unwrap(), b"a");
    assert_eq!(fs::read(&not_a_dir).unwrap(), b"text");
    assert_eq!(host.errors.len(), 1);
}

#[test]
fn move_image_in_place_returns_already_in_target_dir() {
    let root = TempDir::new("move-in-place");
    let dir = root.path().join("Gallery");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("pic.png");
    fs::write(&src, b"same-place").unwrap();

    // 带末尾斜杠、混合斜杠与大小写差异（Windows）都应识别为同一目录。
    let mut raw = dir.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        raw = raw.to_uppercase();
    }
    raw.push('/');
    let equivalent_target = PathBuf::from(raw);

    let mut host = MockHost::with_conflict(ConflictChoice::Overwrite);
    assert_eq!(
        move_image(&src, &equivalent_target, &mut host),
        Ok(MoveOutcome::AlreadyInTargetDir)
    );
    assert_eq!(fs::read(&src).unwrap(), b"same-place");
    assert!(host.conflict_calls.is_empty());
    assert!(host.errors.is_empty());
}

#[test]
fn move_image_missing_source_reports_error_before_conflict_prompt() {
    let root = TempDir::new("move-missing-source");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    // 源文件已缺失，但目标目录恰有同名文件：应直接报错且不弹同名冲突确认框、不破坏目标文件。
    let missing_src = src_dir.join("gone.png");
    let existing_dest = dst_dir.join("gone.png");
    fs::write(&existing_dest, b"keep-dest").unwrap();

    let mut host = MockHost::with_conflict(ConflictChoice::Overwrite);
    let res = move_image(&missing_src, &dst_dir, &mut host);
    assert!(matches!(res, Err(ImageOpError::IoFailed(_))));
    assert!(host.conflict_calls.is_empty());
    assert_eq!(host.errors.len(), 1);
    assert_eq!(host.errors[0].kind, ImageOpKind::Move);
    assert_eq!(host.errors[0].source, missing_src);
    assert_eq!(host.errors[0].destination, Some(existing_dest.clone()));
    assert_eq!(fs::read(&existing_dest).unwrap(), b"keep-dest");
}

// ---------- 同名冲突三选一 ----------

#[test]
fn move_image_conflict_overwrite_replaces_destination() {
    let root = TempDir::new("conflict-overwrite");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();
    let src = src_dir.join("dup.png");
    let dst = dst_dir.join("dup.png");
    fs::write(&src, b"new-image").unwrap();
    fs::write(&dst, b"old-image").unwrap();

    let mut host = MockHost::with_conflict(ConflictChoice::Overwrite);
    assert_eq!(
        move_image(&src, &dst_dir, &mut host),
        Ok(MoveOutcome::Moved {
            destination: dst.clone()
        })
    );
    assert!(!src.exists());
    assert_eq!(fs::read(&dst).unwrap(), b"new-image");
    assert_eq!(host.conflict_calls, vec![(src, dst)]);
    assert!(host.errors.is_empty());
}

#[test]
fn move_image_conflict_auto_rename_increments_and_handles_no_extension() {
    let root = TempDir::new("conflict-rename");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    // 连续冲突：dup.png 与 dup (1).png 均已存在，应落到 dup (2).png。
    let src = src_dir.join("dup.png");
    fs::write(&src, b"v3").unwrap();
    fs::write(dst_dir.join("dup.png"), b"v1").unwrap();
    fs::write(dst_dir.join("dup (1).png"), b"v2").unwrap();

    let mut host = MockHost::with_conflict(ConflictChoice::AutoRename);
    let expected = dst_dir.join("dup (2).png");
    assert_eq!(
        move_image(&src, &dst_dir, &mut host),
        Ok(MoveOutcome::Moved {
            destination: expected.clone()
        })
    );
    assert!(!src.exists());
    assert_eq!(fs::read(dst_dir.join("dup.png")).unwrap(), b"v1");
    assert_eq!(fs::read(dst_dir.join("dup (1).png")).unwrap(), b"v2");
    assert_eq!(fs::read(&expected).unwrap(), b"v3");

    // 无扩展名文件：README -> README (1)。
    let no_ext_src = src_dir.join("README");
    fs::write(&no_ext_src, b"new-readme").unwrap();
    fs::write(dst_dir.join("README"), b"old-readme").unwrap();
    let expected_no_ext = dst_dir.join("README (1)");
    assert_eq!(
        move_image(&no_ext_src, &dst_dir, &mut host),
        Ok(MoveOutcome::Moved {
            destination: expected_no_ext.clone()
        })
    );
    assert!(!no_ext_src.exists());
    assert_eq!(fs::read(dst_dir.join("README")).unwrap(), b"old-readme");
    assert_eq!(fs::read(&expected_no_ext).unwrap(), b"new-readme");

    // 多点号文件名只拆最后一个扩展名。
    fs::write(dst_dir.join("my.art.jpg"), b"orig").unwrap();
    assert_eq!(
        next_available_path(&dst_dir, OsStr::new("my.art.jpg")),
        dst_dir.join("my.art (1).jpg")
    );
}

#[test]
fn move_image_conflict_cancel_leaves_both_files_untouched() {
    let root = TempDir::new("conflict-cancel");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();
    let src = src_dir.join("same.jpg");
    let dst = dst_dir.join("same.jpg");
    fs::write(&src, b"source-bytes").unwrap();
    fs::write(&dst, b"dest-bytes").unwrap();

    let mut host = MockHost::with_conflict(ConflictChoice::Cancel);
    assert_eq!(
        move_image(&src, &dst_dir, &mut host),
        Ok(MoveOutcome::Cancelled)
    );
    assert_eq!(fs::read(&src).unwrap(), b"source-bytes");
    assert_eq!(fs::read(&dst).unwrap(), b"dest-bytes");
    assert!(host.errors.is_empty());
}

// ---------- 跨卷回退与失败保底 ----------

#[test]
fn move_image_cross_volume_fallback_succeeds_for_fresh_and_overwrite() {
    let root = TempDir::new("cross-vol-ok");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    // 1. 全新目标路径跨卷移动。
    let src1 = src_dir.join("one.png");
    fs::write(&src1, b"payload-1").unwrap();
    let mut host = MockHost::new();
    let mut backend = CrossVolumeBackend::succeed();
    assert_eq!(
        move_image_with_backend(&src1, &dst_dir, &mut host, &mut backend),
        Ok(MoveOutcome::Moved {
            destination: dst_dir.join("one.png")
        })
    );
    assert!(
        backend.rename_called
            && backend.copy_called
            && backend.commit_called
            && backend.remove_called
    );
    assert!(!src1.exists());
    assert_eq!(fs::read(dst_dir.join("one.png")).unwrap(), b"payload-1");
    assert!(!dir_has_temp_files(&dst_dir));

    // 2. 覆盖已有文件跨卷移动。
    let src2 = src_dir.join("two.png");
    let dst2 = dst_dir.join("two.png");
    fs::write(&src2, b"payload-2-new").unwrap();
    fs::write(&dst2, b"payload-2-old").unwrap();
    let mut overwrite_host = MockHost::with_conflict(ConflictChoice::Overwrite);
    let mut backend2 = CrossVolumeBackend::succeed();
    assert_eq!(
        move_image_with_backend(&src2, &dst_dir, &mut overwrite_host, &mut backend2),
        Ok(MoveOutcome::Moved {
            destination: dst2.clone()
        })
    );
    assert!(!src2.exists());
    assert_eq!(fs::read(&dst2).unwrap(), b"payload-2-new");
    assert!(!dir_has_temp_files(&dst_dir));
    assert!(overwrite_host.errors.is_empty());
}

#[test]
fn move_image_cross_volume_copy_failure_cleans_temp_and_keeps_source() {
    let root = TempDir::new("cross-vol-copy-fail");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();
    let src = src_dir.join("big.png");
    let existing = dst_dir.join("big.png");
    fs::write(&src, b"original-source").unwrap();
    fs::write(&existing, b"existing-dest").unwrap();

    let mut host = MockHost::with_conflict(ConflictChoice::Overwrite);
    let mut backend = CrossVolumeBackend {
        fail_copy_after_partial_write: true,
        ..CrossVolumeBackend::succeed()
    };

    let res = move_image_with_backend(&src, &dst_dir, &mut host, &mut backend);
    assert!(matches!(res, Err(ImageOpError::IoFailed(_))));
    assert_eq!(fs::read(&src).unwrap(), b"original-source");
    assert_eq!(fs::read(&existing).unwrap(), b"existing-dest");
    assert!(!dir_has_temp_files(&dst_dir));
    assert_eq!(host.errors.len(), 1);
    assert_eq!(host.errors[0].kind, ImageOpKind::Move);
}

#[test]
fn move_image_cross_volume_commit_failure_cleans_temp_and_keeps_source() {
    let root = TempDir::new("cross-vol-commit-fail");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();
    let src = src_dir.join("locked.png");
    let existing = dst_dir.join("locked.png");
    fs::write(&src, b"source-safe").unwrap();
    fs::write(&existing, b"dest-safe").unwrap();

    let mut host = MockHost::with_conflict(ConflictChoice::Overwrite);
    let mut backend = CrossVolumeBackend {
        fail_commit: true,
        ..CrossVolumeBackend::succeed()
    };

    let res = move_image_with_backend(&src, &dst_dir, &mut host, &mut backend);
    assert!(matches!(res, Err(ImageOpError::IoFailed(_))));
    assert!(backend.copy_called && backend.commit_called && !backend.remove_called);
    assert_eq!(fs::read(&src).unwrap(), b"source-safe");
    assert_eq!(fs::read(&existing).unwrap(), b"dest-safe");
    assert!(!dir_has_temp_files(&dst_dir));
    assert_eq!(host.errors.len(), 1);
}

#[test]
fn move_image_cross_volume_remove_source_failure_preserves_source() {
    let root = TempDir::new("cross-vol-rm-fail");
    let src_dir = root.path().join("src");
    let dst_dir = root.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    // 非覆盖场景：删源失败时保留源文件并回滚刚落盘的新副本。
    let src = src_dir.join("keep.png");
    fs::write(&src, b"keep-me").unwrap();
    let mut host = MockHost::new();
    let mut backend = CrossVolumeBackend {
        fail_remove_source: true,
        ..CrossVolumeBackend::succeed()
    };
    let res = move_image_with_backend(&src, &dst_dir, &mut host, &mut backend);
    assert!(matches!(res, Err(ImageOpError::IoFailed(_))));
    assert_eq!(fs::read(&src).unwrap(), b"keep-me");
    assert!(!dst_dir.join("keep.png").exists());
    assert!(!dir_has_temp_files(&dst_dir));
    assert_eq!(host.errors.len(), 1);

    // 覆盖场景：删源失败时保留源文件，不破坏已有目标文件。
    let src_ow = src_dir.join("ow.png");
    let dst_ow = dst_dir.join("ow.png");
    fs::write(&src_ow, b"ow-new").unwrap();
    fs::write(&dst_ow, b"ow-old").unwrap();
    let mut host_ow = MockHost::with_conflict(ConflictChoice::Overwrite);
    let mut backend_ow = CrossVolumeBackend {
        fail_remove_source: true,
        ..CrossVolumeBackend::succeed()
    };
    let res_ow = move_image_with_backend(&src_ow, &dst_dir, &mut host_ow, &mut backend_ow);
    assert!(matches!(res_ow, Err(ImageOpError::IoFailed(_))));
    assert_eq!(fs::read(&src_ow).unwrap(), b"ow-new");
    assert!(dst_ow.exists());
    assert!(!dir_has_temp_files(&dst_dir));
}

// ---------- 常用移动目录展示名消歧与路径规范化去重 ----------

#[test]
fn format_move_target_labels_prefers_alias_and_falls_back_to_leaf_or_root() {
    let labels = format_move_target_labels(&[
        MoveTargetRef::new(r"D:\Pics\Anime", Some("  二次元精选  ")),
        MoveTargetRef::new(r"D:\Pics\Wallpaper\", Some("   ")),
        MoveTargetRef::new(r"E:\Photos\Scenery", None),
        MoveTargetRef::new(r"C:\", None),
        MoveTargetRef::new(r"\\NAS\Share", None),
        MoveTargetRef::new(r"\\NAS\Share\Archive\", None),
    ]);
    assert_eq!(
        labels,
        vec![
            "二次元精选",
            "Wallpaper",
            "Scenery",
            r"C:\",
            r"\\NAS\Share",
            "Archive",
        ]
    );
}

#[test]
fn format_move_target_labels_disambiguates_duplicate_unaliased_leaf_names_case_insensitively() {
    let labels = format_move_target_labels(&[
        MoveTargetRef::new(r"D:\Work\Fav", None),
        MoveTargetRef::new(r"E:\Personal\fav/", None),
        MoveTargetRef::new(r"F:\Other\Fav", Some("手动别名")),
        MoveTargetRef::new(r"C:\Unique", None),
        MoveTargetRef::new(r"C:\RootChild", None),
        MoveTargetRef::new(r"D:\rootchild\", None),
    ]);
    assert_eq!(
        labels,
        vec![
            "Work / Fav",
            "Personal / fav",
            "手动别名",
            "Unique",
            "C: / RootChild",
            "D: / rootchild",
        ]
    );

    // 仅一条无别名条目与其他带别名条目末尾文件夹名相同时，不触发无谓消歧。
    let single_unaliased = format_move_target_labels(&[
        MoveTargetRef::new(r"D:\Work\Fav", Some("工作")),
        MoveTargetRef::new(r"E:\Personal\Fav", None),
    ]);
    assert_eq!(single_unaliased, vec!["工作", "Fav"]);
}

#[test]
fn normalize_path_key_and_dedup_handle_windows_equivalences() {
    let variants = [
        r"D:\Pics\Fav",
        r"d:/pics/fav/",
        r"D:\Pics\Fav\\\",
        r"\\?\D:\Pics\Fav\",
        r"D:\Pics\.\Sub\..\Fav",
    ];
    for candidate in &variants {
        assert_eq!(normalize_path_key(candidate), r"d:\pics\fav");
        assert!(same_path(variants[0], candidate));
    }

    assert!(same_path(r"C:\", r"c:/"));
    assert_eq!(normalize_path_key(r"C:\"), r"c:\");
    assert!(same_path(r"\\?\UNC\NAS\Share\Anime\", r"\\nas\share\anime"));

    let existing = [r"D:\Pics\Fav\", r"E:\Archive"];
    assert!(contains_normalized_path(existing, r"d:/pics/fav"));
    assert!(!contains_normalized_path(existing, r"D:\Pics\Other"));
    assert!(!contains_normalized_path(existing, "   "));

    let deduped = dedup_by_normalized_path(
        vec![
            (r"D:\Pics\Fav\", "first"),
            (r"d:/pics/fav", "dup-should-drop"),
            (r"E:\Archive", "second"),
            ("   ", "empty-should-drop"),
            (r"\\?\E:\archive\", "dup-verbatim-should-drop"),
        ],
        |(path, _)| path,
    );
    assert_eq!(
        deduped,
        vec![(r"D:\Pics\Fav\", "first"), (r"E:\Archive", "second")]
    );

    let root = TempDir::new("same-dir");
    let sub = root.path().join("Sub");
    fs::create_dir_all(&sub).unwrap();
    let dotted = sub.join(".").join("..").join("Sub");
    assert!(same_directory(&sub, &dotted));
}
