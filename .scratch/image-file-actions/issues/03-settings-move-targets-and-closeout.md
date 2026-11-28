# 03: 设置窗常用移动目录管理与专题收口

**What to build:** 在设置窗中新增「常用移动目录」管理区块，让用户能一站式添加、重命名（编辑自定义别名）、调整顺序和删除全局常用移动目录，改后即时落盘并同步到本相框及多开其他相框的右键「移动图片」子菜单；同时为设置窗主体增加纵向滚动支持，确保目录条目增多或在较小屏幕上也能完整访问全部设置项而不溢出。最后补齐用户文档、工程决定笔记与 Windows 实机验收清单，完成整个图片整理专题的交付收口。

**Blocked by:** 02: 右键移动图片到自定义目录（含冲突三选一、跨盘与全局热同步）

**Status:** resolved

## Acceptance criteria

- [x] 设置窗新增「常用移动目录」区块：提供「添加目录…」按钮（弹出系统文件夹选择框，选中后若未重复则追加到列表末尾并保存；重复路径不产生重复条目），以及逐条展示的条目行（自定义别名输入框、路径显示及完整路径提示、上移、下移、删除按钮）。
- [x] 常用移动目录的添加、编辑别名（支持清空别名回退为自动目录名）、上移、下移、删除操作统一接入设置窗会话机的点选与动作通道；操作后即时落盘到全局配置并反映在本相框右键子菜单，同时不破坏原有图库路径与自定义秒数草稿的失焦延迟结算与否决语义。
- [x] 当另一扇相框（或本相框通过「选择其他目录…」自动追加）更新了全局常用移动目录时，设置窗打开状态下能正确同步最新目录列表与别名基线，不回滚或覆盖外部新改动。
- [x] 设置窗主体外层套纵向滚动容器，保持固定窗宽与合理默认高度，常用目录条目较多时可平滑滚动且无控件截断，原有所有设置区块（图库文件夹、播放模式、切换动画、切换间隔、外观、当前图、恢复默认、开机自启、窗口吸附）显示与行为不变，不顺带升格尚未生效的悬停暂停或显示文件名。
- [x] 设置窗会话机自动化测试覆盖常用移动目录的添加、改别名、排序、删除动作产出，以及与原有路径/秒数草稿失焦待结算、关闭丢弃、重扫/选文件夹否决的交互回归测试。
- [x] 更新仓库用户文档（操作表与设置窗说明，注明右键菜单新增的移动与删除项及设置窗常用移动目录管理）。
- [x] 按仓库工程决定笔记规范撰写并校验本次专题实施笔记（明确记录对既有菜单瘦身口径的显式增补关系、文件操作接缝与跨盘/冲突处理取舍），确保笔记校验脚本通过。
- [x] 产出面向本专题的 Windows 实机验收清单，覆盖：删除真进回收站并可还原、「选择其他目录…」自动追加、同名冲突原生三按钮框（覆盖 / 自动重命名 / 取消）、跨盘移动、目录不存在不建目录与错误框+日志、1.5 秒轻提示在三种外观下效果与零重绘、设置窗增删改排序及多开热同步。
- [x] 通过仓库唯一检查入口全部检查（格式化、静态检查与全目标测试全绿）。

## Context

- 父规格：[相框右键菜单图片整理：删除与移动](../spec.md)
- 须遵守既有设置窗边界架构决定（ADR-0003）：不顺带升格悬停暂停与显示文件名两个未生效键；保持设置窗草稿时序与现有单向会话动作流一致。
- 本票负责与既有菜单瘦身工程笔记的口径对齐与整专题收口。

## Comments

- 2026-11-28 实现、文档、工程笔记与自动化验证全部收口，`Status` 置为 `needs-info`（待用户按 `real-machine-check-image-file-actions.md` 在 Windows 真机完成全部实机项勾验后转 `resolved`）：
  - **实现摘要**：`src/settings_session.rs` 扩展 `EffectiveValues`、`Picks` 与 5 个 `SessionAction`（`PickMoveTarget`、`UpdateMoveTargetAlias`、`MoveTargetUp`、`MoveTargetDown`、`RemoveMoveTarget`），外部热同步按规范化路径对齐别名草稿、不覆盖远端改动并保持 `PickMoveTarget` 否决待结算；`src/bin/moe-frame/settings_ui.rs` 设定窗尺寸 `[420.0, 720.0]` 并套 `ScrollArea::vertical()`，实现「常用移动目录」区块（按路径 `push_id` 防排序错位），严守 ADR-0003 未升格 P1 键。
  - **文档与笔记收口**：更新 `README.md`；新增 `.agents/notes/implemented/feature/2026-11-28-image-file-actions.md` 并在 `.agents/notes/implemented/feature/2026-11-22-menu-settings-split.md` 的 `## Consequences` 末尾补齐双向互链（未改旧 `## Decision`）；新增仓库根 `real-machine-check-image-file-actions.md`；三份文档 `GLOSSARY.md` 禁用词命中为 0。
  - **验证与审查**：在原生 PowerShell 等价跑通 `scripts/check.sh` 全部三项（本机 WSL bash 未装发行版）：`cargo fmt --check`（0 diff）、`cargo clippy --all-targets -- -D warnings`（0 warnings）、`cargo test --all-targets`（536 passed / 0 failed / 0 ignored across 30 suites，含 `settings_session` 35 条）；笔记校验 `verify-agent-note-tree.ts`（69 篇通过）与 `verify-archived-agent-notes.ts` 通过，`verify-agent-note-format.ts` 对本次新增及互链两篇均 0 报错；双轴审查（Spec & Standards）无阻塞通过。
- 2026-11-28 用户在 Windows 实机完成验证通过，状态置 `resolved`。
