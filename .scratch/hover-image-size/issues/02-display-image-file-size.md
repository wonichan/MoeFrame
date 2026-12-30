# 02: 后台解码随手采样文件字节数

**What to build:** 扩展产品图片解码返回结构 `DisplayImage`（`src/loading.rs`），新增 `pub file_size_bytes: Option<u64>`；在 `load_image_observed` 打开图片文件句柄后顺手通过 `file.metadata().ok().map(|m| m.len())` 采样磁盘字节数，查询失败静默记录 `None` 不影响解码，确保预加载缓存与刷新流程天然携带字节数、界面线程零磁盘访问。在 `tests/decode_equivalence.rs` 补齐真实临时文件字节数精确一致断言。

**Blocked by:** None (can start immediately)

**Status:** resolved

## Acceptance criteria

- [x] `DisplayImage` 新增 `pub file_size_bytes: Option<u64>`。
- [x] `load_image_observed` 直接复用已打开的 `File` 句柄读取元数据长度，不新增第二次文件打开或路径查询；元数据查询失败时记录 `None` 且图片正常解码返回。
- [x] 预加载缓存与刷新继续复用 `DisplayImage` 结构，不剥离或丢弃 `file_size_bytes`。
- [x] `tests/decode_equivalence.rs` 断言 `load_display` 与 `load_image` 返回的 `file_size_bytes` 一致，且等于真实临时图片文件在磁盘上的 `std::fs::metadata(path).unwrap().len()`。
- [x] `cargo test --test decode_equivalence` 通过。

## Context

- 父规格：[悬停信息浮层增加图片文件大小](../spec.md)
- 代码范围：`src/loading.rs`、`tests/decode_equivalence.rs`

## Comments

- 2026-12-30 已在集成分支 `feature/hover-image-size` 完成并验证（提交 `d5a8085`）：`DisplayImage.file_size_bytes` 复用已打开 `File` 句柄读取元数据长度（失败静默记 `None`），`tests/decode_equivalence.rs` 与全量 `scripts/check.ps1` 均通过，置为 `resolved`。注：常规文件难以可靠注入 `file.metadata()` 失败，仅通过代码路径核对保证降级为 `None`。
