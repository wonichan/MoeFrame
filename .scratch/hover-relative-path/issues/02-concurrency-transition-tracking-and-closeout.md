# 02: 并发状态让位、切换动画即时更新、Win32 失焦离窗追踪与专题收口

**What to build:** 补全悬停相对路径浮层与宿主并发交互及操作系统窗口边界的协作，并完成专题文档与检查收口：在拖动、缩放、右键菜单展开、底部 1.5 秒轻提示显示、无图空状态与关闭隐藏到托盘期间立即抑制隐藏悬停浮层（并在轻提示到期或抑制解除且鼠标仍在画面区域时恢复）；扩展宿主在飞切换动画以追踪目标新图路径，使自动轮播或按键切图起播动画瞬间即无缝更新胶囊文字而不打断已显状态；在相框窗口 Win32 子类化薄壳补充 `TrackMouseEvent`（`TME_LEAVE`）与 `WM_MOUSELEAVE` 轻量追踪，保证未激活（失焦）相框照常响应悬停且快速划出或被遮挡绝不残留；最终补齐端到端回归测试、撰写入库并校验工程决策笔记，以及产出 Windows 实机验收清单并跑通全量检查。

**Blocked by:** 01: 悬停相对路径基础闭环（纯逻辑模块 + 三外观只读胶囊 + 零重绘唤醒）

**Status:** resolved

## Acceptance criteria

- [x] 宿主在飞切换动画追踪目标新图路径；播放切换动画期间「当前展示路径」优先取目标新图路径，正在显现或淡入中的悬停浮层立即更新为新图相对路径而不重置计时或闪烁消失；空状态或切换失效回空时正确隐藏。
- [x] 拖动窗口、拖边或拖角缩放、右键菜单展开、底部 1.5 秒轻提示有效期间、无图空状态以及窗口关闭隐藏到托盘期间，悬停相对路径浮层立即隐藏并重置状态；轻提示到期消失或交互结束后若指针仍在画面区域内可按等待期恢复。
- [x] 相框窗口 Win32 子类化薄壳在收到窗口指针移动时按需注册 `TrackMouseEvent(TME_LEAVE)` 并在失焦悬停期间必要时触发界面唤醒；收到 `WM_MOUSELEAVE` 时立即清除窗内追踪标记、向宿主同步指针离开事实并请求一帧重绘，使浮层立即进入淡出直至归零。
- [x] 宿主无头 UI 回归测试完整覆盖：切换动画期间路径文字立即切到目标新图且不打断已显态、底部轻提示显示期间路径让位隐藏及到期后恢复、拖动/缩放/右键菜单/关闭隐藏期间立即隐藏重置，以及窗口离开事件触发淡出归零。
- [x] 按仓库工程决策笔记规范撰写并校验本专题实施笔记（记录纯逻辑模块接口、与既有 ADR-0003/术语表边界、切换动画目标追踪、`WM_MOUSELEAVE` 追踪与零重绘调度取舍），且新增代码、注释与文档严格遵守项目术语表（无避用词）。
- [x] 产出面向本专题的 Windows 实机验收清单（覆盖失焦悬停、快速划出与遮挡不残留、三种外观与高 DPI 观感、胶囊区域透传拖动/双击/右键、超长中文深层子目录省略与稳态零重绘），并通过仓库唯一检查入口全部检查。

## Context

- 父规格：[悬停浮现图片相对路径](../spec.md)
- 前置工单：[01: 悬停相对路径基础闭环](01-hover-relative-path-baseline.md)
- 遵循既有 ADR-0003、ADR-0005 与 `GLOSSARY.md` 术语口径。

## Comments

- 2026-12-02 代码、文档、工程笔记、实机清单与双轴审查修复已完成（集成分支 `feature/hover-relative-path`：`e8e4e4c` 落地工单 02，`7fce3c8` 合并双轴审查修复），`Status` 置 `needs-info`（待用户在 Windows 真机按 `real-machine-check-hover-relative-path.md` 逐项勾验后转 `resolved`）：
  - **实现摘要**：`HostTransition` 保存目标新图 `target: PathBuf`；`FrameApp::hover_image_path`、`hover_path_suppressed` 与帧尾 `sync_hover_path_suppression` 打通切换动画即时更新、轻提示让位恢复与拖动/缩放/菜单/隐藏复位；`snap_subclass.rs` 以单一 `HOVER_TRACK_STATE`（`Mutex<Win32MouseLeaveState>`）与 `MouseMoveAction` 承接 `TrackMouseEvent(TME_LEAVE)` / `WM_MOUSELEAVE` / 隐藏置位，并移除 `egui::Event::PointerMoved` 反向覆盖较新 `WM_MOUSELEAVE` 的快速离窗竞态。
  - **文档与笔记**：更新 `README.md` 操作表与目录地图；产出 `real-machine-check-hover-relative-path.md`；新增并验证 `.agents/notes/implemented/feature/2026-12-02-hover-relative-path.md`，清理新增代码注释与文档中 `GLOSSARY.md` 避用词。

- 2026-12-10：用户在本聊天确认本工单的实机清单已全部验完，Status 置 resolved，验证债清零。
