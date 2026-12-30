# 03: 宿主双槽配对缓存、悬停信息浮层绘制与文档更新

**What to build:** 在宿主 `FrameApp` 的当前图纹理槽 `texture` 与传入图纹理槽 `incoming` 旁配对维护 `texture_file_size: Option<u64>` 与 `incoming_file_size: Option<u64>`，在上传、转正（直接提交/切换动画完成/显示数据刷新替换）、丢弃传入槽与清空空状态全部生命周期路径上严格同步；提供与「当前悬停展示路径」同源口径的展示信息查询（切换动画进行中优先取 `incoming_file_size`）；在 `paint_hover_path` 改调 `elide_path_with_size_single_line`；补齐无头 UI 回归测试并同步更新 `README.md` 悬停信息浮层说明。

**Blocked by:** 01, 02

**Status:** resolved

## Acceptance criteria

- [x] `FrameApp` 维护与 `texture`/`incoming` 严格配对的 `texture_file_size`/`incoming_file_size`，并在 `upload`、`Effect::Scan`、`Reply::ScanCompleted`（空图库）、`Reply::Refreshed`（`RefreshDecision::Swap`）、`finish_navigation_load`、`advance_transition` 与 `apply_image_removed` 中同步写入、转正与清空。
- [x] `hover_image_target` / `hover_display_info` 保证路径与文件字节数同源配对：切换动画且双槽就绪时取 `(transition.target, self.incoming_file_size)`，否则取 `(showing_path, self.texture_file_size)`，空状态返回 `None`。
- [x] `paint_hover_path` 调用 `elide_path_with_size_single_line`，保持单行同字号同色同胶囊、三外观裁剪、只读鼠标透传、并发抑制让位与稳态零重绘基线（全显/全隐均 `HoverWakeup::None`）不变；字节数缺失时静默降级为纯相对路径。
- [x] 无头 UI 回归测试覆盖：有大小显示 `<相对路径> · <大小>`、无大小静默降级纯路径、三外观内裁剪不误触、切换动画即时切换目标新图路径与大小且不打断显现、动画完成后保持一致、显示数据刷新更新文件大小、空状态同步清空、窄窗三级降级（保大小省路径 → 极窄窗弃大小保路径 → 极端小跳过）、全显与全隐稳态 `HoverWakeup::None`。
- [x] 更新 `README.md` 中悬停信息浮层段落与操作表描述，严格符合 `GLOSSARY.md` 术语口径。
- [x] 仓库唯一检查入口 `powershell -File scripts/check.ps1` 通过。

## Context

- 父规格：[悬停信息浮层增加图片文件大小](../spec.md)
- 前置工单：[01](01-hover-size-format-and-elision.md)、[02](02-display-image-file-size.md)
- 代码范围：`src/bin/moe-frame.rs`、`src/bin/moe-frame/app.rs`、`src/bin/moe-frame/texture.rs`、`src/bin/moe-frame/transition.rs`、`src/bin/moe-frame/image_actions.rs`、`src/bin/moe-frame/frame_paint.rs`、`src/bin/moe-frame/ui_regressions/harness.rs`、`src/bin/moe-frame/ui_regressions/hover_path_display.rs`、`src/bin/moe-frame/ui_regressions/hover_path_lifecycle.rs`、`README.md`

## Comments

- 2026-12-30 代码、无头 UI 回归测试、`README.md` 更新与双轴评审修复已完成（集成分支 `feature/hover-image-size`：`db1451c` 初次落地，`968a944` 收敛 `TextureSlot`、命名 `HoverImageTarget` / `HoverDisplayInfo`、消除重复常量/测试夹具与内部字段断言并补齐极简外观裁剪及真实字体文件名中间省略断言），`powershell -File scripts/check.ps1` 全绿通过。置为 `needs-info`：待用户在 Windows 实机按父规格「Windows 实机验收边界」完成 4 项人工验收（资源管理器体积口径核对、拖窄三级降级与异形相框/圆角内沿目检、连续切图同步跳变、静止悬停/全隐 CPU 归零）后再转为 `resolved`。

- 2026-12-30：用户在本聊天确认已人工实机验收通过，`Status` 置 `resolved`。
