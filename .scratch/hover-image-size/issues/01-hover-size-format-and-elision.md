# 01: 文件大小格式化与单行路径/大小组合省略（纯逻辑库）

**What to build:** 在共享库既有悬停信息纯逻辑模块 `src/hover_path.rs` 中新增两项不依赖 GUI 与 OS 的纯函数：`format_file_size`（1024 进制 `< 1 KB` / 整数 `KB` / 两位小数 `MB` / 两位小数 `GB` 及跨档四舍五入进位）与 `elide_path_with_size_single_line`（宽度充足完整拼接 ` · <大小>`、中度窄窗优先保后缀并左省前置目录或中间省略文件名主名且校验字偶距溢出、极窄窗舍弃后缀回退纯路径省略、超窄返回空串），并在 `tests/hover_path.rs` 补齐边界回归测试。

**Blocked by:** None (can start immediately)

**Status:** resolved

## Acceptance criteria

- [x] `format_file_size(bytes: u64) -> String`：
  - `0`、`1`、`1023` 输出 `< 1 KB`；
  - `1024` 输出 `1 KB`，四舍五入（`1535` → `1 KB`、`1536` → `2 KB`）；
  - KB→MB 进位临界点：`1_048_063` → `1023 KB`，`1_048_064`（1023.5 KB）→ `1.00 MB`；
  - MB 档两位小数：`1_048_576` → `1.00 MB`，`2_464_154` → `2.35 MB`；
  - MB→GB 进位临界点：`1_073_736_581` → `1023.99 MB`，`1_073_736_582`（1023.995 MB）→ `1.00 GB`；
  - GB 档两位小数：`1_342_177_280` → `1.25 GB`；超大值（含 `u64::MAX`）无溢出、无 panic。
- [x] `elide_path_with_size_single_line(path: &str, file_size_bytes: Option<u64>, max_width: f32, measure: F) -> String`：
  - `path` 为空或 `max_width` 非正/非有限值返回空串；
  - `file_size_bytes` 为 `None` 时直接委托 `elide_path_single_line`；
  - 宽足时返回 `<path> · <size>`；
  - 超宽时先扣除 ` · <size>` 宽度调用 `elide_path_single_line` 并用 `measure` 校验整体宽度 `<= max_width`（字偶距微溢时有界收窄重试），且左侧结果非空且未退化为纯 `…`（原路径本身为 `…` 除外）；
  - 极窄导致左侧路径退化为 `…` 或空串时舍弃大小后缀，回退 `elide_path_single_line(path, max_width, measure)`；
  - 含中文/日文等宽字符与根目录无子目录路径均按字符边界安全省略。
- [x] 原有 `relative_display_path`、`elide_path_single_line`、`HoverRevealState` 行为保持向后兼容，无新增依赖。
- [x] `tests/hover_path.rs` 覆盖上述全部断言且 `cargo test --test hover_path` 通过。

## Context

- 父规格：[悬停信息浮层增加图片文件大小](../spec.md)
- 代码范围：`src/hover_path.rs`、`tests/hover_path.rs`

## Comments

- 2026-12-30 已在集成分支 `feature/hover-image-size` 完成并验证（提交 `167aeab`，注释卫生跟进 `968a944`）：`format_file_size`（`u128` 精确四舍五入与进位）与 `elide_path_with_size_single_line`（三级省略与字偶距有界重试）均通过 `tests/hover_path.rs` 与全量 `scripts/check.ps1`，置为 `resolved`。
