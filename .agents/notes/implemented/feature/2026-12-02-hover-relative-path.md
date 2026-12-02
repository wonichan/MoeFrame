# Agent Note: 相框悬停相对路径浮层

Status: implemented

## Problem

用户在日常桌面欣赏多级子目录收藏图库时，单看相框画面无法得知当前图片所在的子目录与文件名，必须右键打开设置窗再跳转资源管理器或复制路径，操作链路过长；同时，直接常驻文字会遮挡画面主体，而光标短暂路过窗口就闪烁文字或引入空闲重绘轮询又会破坏安静常驻体验。

若直接重用既有保留配置键 `display.show_filename` 或将设置项暴露进设置窗，不仅会打破 `docs/adr/0003-settings-window-boundary.md` 的设置窗边界，也会混淆领域概念（`GLOSSARY.md` 将常驻控制栏与悬停停轮播分别独立命名，而本特性是常驻生效的纯只读「悬停相对路径浮层」）。此外，在宿主侧落地该浮层还面临三处结构难点：切换动画期间行为核心 `core.view()` 仍停留在旧图直到完成回执；轻提示、右键菜单与原生拖动/缩放发生时若仅在面板阶段判定会晚一帧隐藏；Windows 无边框透明窗口在失焦状态下快速甩出或被他窗遮挡时，`winit` 偶发未即时同步 `PointerGone` 或抑制同坐标唤醒。

## Decision

### 共享库纯逻辑接缝（`src/hover_path.rs`、`src/image_ops.rs`）

- 新增不依赖 GUI 与操作系统的纯逻辑模块 `src/hover_path.rs`，在 `src/lib.rs` 以 `pub mod hover_path` 暴露：
  - **共享 Windows 路径解析与相对路径计算**：在 `src/image_ops.rs` 提取统一的 `pub(crate)` Windows 路径解析器（`WindowsPathRoot`、`ParsedWindowsPath`、`parse_windows_path`），供 `image_ops`（`normalize_windows_path_key` / `extract_folder_leaf_and_parent`）与 `hover_path::relative_display_path` 共用，消除重复的盘符、UNC、`\\?\` 剥离与 `.` / `..` 段规范化实现。`relative_display_path(library_root, image_path)` 大小写不敏感比较并剥离图库根前缀，同时保留剩余段原始大小写以原生 `\` 拼接；位于图库根目录时只输出文件名；根目录缺失或无法剥离前缀时安全回退纯文件名（兜底原路径文本）。
  - **字体解耦的单行智能省略**：`elide_path_single_line(path, max_width, measure)` 通过宽度回调与具体字体解耦，宽足时原样返回；超宽时优先保留完整文件名与扩展名并从最外层目录向左逐级省略并冠以 `…\`；`…\文件名` 仍超宽时先在 `…\` 前缀下对主名做中间省略，再检查纯 `filename` 是否可干净容纳，其后依次尝试无前缀中间省略、`…{ext}` 与 `head…`（按 Unicode 字符边界切分）。`try_middle_elide_with_prefix` 对 `stem_chars.len() <= 1` 永不生成 `{prefix}{first}…{ext}`，对 `stem_chars.len() == 2` 仅当省略结果严格窄于未省略原串时采用，避免 `2025\a.png` 退化为更长的 `a….png` 或 `…\….png`。
  - **悬停时序状态机**：`HoverRevealState` 冻结常量为 300ms 停留延迟（`HOVER_DWELL_MS`）、150ms 淡入（`HOVER_FADE_IN_MS`）、120ms 淡出（`HOVER_FADE_OUT_MS`）。进入画面区后微动不重置等待截止，未满 300ms 移出直接归零无淡出；淡入/淡出中途折返自当前不透明度平滑过渡；任一抑制条件生效立即清零不透明度回 `Hidden`，抑制解除后若仍在画面区内重新按 300ms 等待期起计；输出 `HoverWakeup::{None, DwellUntil(u64), AnimateUntil(u64)}`。

### 底部胶囊视觉同源与三外观只读透传（`src/bin/moe-frame/frame_paint.rs`、`image_actions.rs`、`frame_ui.rs`）

- 将既有 1.5 秒轻提示的底部深色半透明圆角胶囊排版与落笔提取为共用 `BottomCapsuleLayout`、`capsule_text_color` 与 `paint_bottom_capsule`，`paint_toast` 与 `paint_hover_path` 共用同一视觉参数并将透明度按状态机输出缩放。
- `paint_hover_path` 在极简、内置画框与自定义相框图三条绘制路径末尾调用，仅落在当帧算出的 `image_rect` 底部居中并强制 `with_clip_rect(image_rect)` 裁剪（避开内置框体/卡纸与自定义透明外轮廓）；可用宽高不足时直接跳过绘制；全程只用 `Painter` 只读落笔、不注册交互 `Area` 或控件，保证拖动、双击打开原图与右键菜单 100% 透传（单测经 `FrameApp::test_open_image_sink` 拦截 `Effect::OpenImage` 验证而不拉起外部进程）。

### 切换动画目标路径追踪（`src/bin/moe-frame/transition.rs`、`app.rs`）

- 扩展 `HostTransition` 保存来自 `Effect::StartTransition` 的目标新图 `target: PathBuf`（由 `begin_transition` 接收入参）。
- `FrameApp::hover_image_path` 在 `core.view()` 为 `View::Showing(_)` 且切换动画有效（`transition`、`texture` 与 `incoming` 同在）时优先返回 `transition.target`，否则返回已提交显示路径；回到 `View::Empty` 时返回 `None`。切换动画起播瞬间浮层文字立即切向目标新图而不重置 `HoverRevealState` 计时或透明度；移走最后一张图或回空时同步清零隐藏。

### 并发抑制、帧尾同步与轻提示协作（`src/bin/moe-frame/app.rs`、`frame_ui.rs`、`image_actions.rs`）

- `FrameApp::hover_path_suppressed(ctx)` 在以下任一条件成立时返回 `true`：`hover_image_path().is_none()`、`!self.core.frame_visible()`、`self.native_gesture.is_some()`、`self.toast.is_some()` 或 `egui::Popup::is_any_open(ctx)`。
- 因 `CentralPanel` 早于 `context_menu`、`handle_pointer` 与 `execute_menu_image_action` 执行，帧尾在 `next_frame_delay` 之前调用 `sync_hover_path_suppression(&ctx, now)`：若本帧已进入抑制态则立即清零状态机，且若本帧绘制阶段曾画出可见浮层（`opacity > 0.0`），立即调用 `ctx.request_repaint()` 在下一帧抹除残留。`Effect::HideFrame` 与 `apply_image_removed` 在直接效果分发路径上同样立即清零状态；帧首轻提示到期清零后，`update_hover_path` 自动见 `suppressed = false` 并为仍在 `image_rect` 内的光标重新预约 300ms 等待期。

### Win32 子类化离开追踪、失焦悬停与零重绘唤醒（`src/bin/moe-frame/snap_subclass.rs`、`app.rs`、`frame_ui.rs`、`README.md`）

- 延续 [WM_MOVING 实时吸附](../../implemented/feature/2026-11-24-wm-moving-snap.md) 与 [贴边停靠](../../implemented/feature/2026-11-29-edge-dock.md) 的相框窗口子类化架构，在 `snap_subclass.rs` 新增单一统一状态锁 `HOVER_TRACK_STATE: Mutex<Win32MouseLeaveState>` 与命名动作结构 `MouseMoveAction { arm_tme_leave, wake_ui }`：
  - 收到 `WM_MOUSEMOVE`（非模态捕获拖放期）时，通过 `Win32MouseLeaveState::begin_mouse_move` 置窗内标记、清除离开标记；若 `action.arm_tme_leave` 则在锁外调用 `TrackMouseEvent(TME_LEAVE)` 并写回武装态，若 `action.wake_ui` 则经 `WAKEUP_CTX` 请求一次重绘，使失焦悬停与同坐标覆窗撤离即时启动而无需空闲轮询。
  - 收到系统 `WM_MOUSELEAVE` 时通过 `on_mouse_leave` 解除武装、清窗内标记并置位离开事实，同时经 `WAKEUP_CTX` 唤醒一帧重绘，使快速划出透明外轮廓或被他窗遮挡时立即进入 120ms 淡出归零。
  - 模态手势结束（`end_drag_session`）经 `on_drag_end` 解除追踪武装以便下次移动重注册；`Effect::HideFrame` 经 `on_hide` 同步置隐藏离开态防重显沿用旧指针坐标；`uninstall` 经 `reset` 清零全部追踪状态。
  - `resolve_hover_inside_image(hwnd, image_rect, hover_pos, win32_pointer_left) -> bool` 在真实窗口（`hwnd != 0`）下以 Win32 消息队列时序为权威裁决：`win32_pointer_left == true` 时一律判为 `false`（绝不被同帧缓冲的 `egui::Event::PointerMoved` 覆盖），直到更新的 `WM_MOUSEMOVE` 在子类化层清除 `pointer_left`；无头测试（`hwnd == 0`）仅依赖 egui `hover_pos()`。
- `next_frame_delay`（`src/bin/moe-frame/frame_ui.rs`）纳入 `HoverWakeup`：`AnimateUntil` 与切换动画同级按 `<= 16ms` 推进，`DwellUntil` 与轻提示/几何落盘/轮播截止取最早单次唤醒，全显与全隐稳态返回 `HoverWakeup::None` 并在无其他截止时严格保持返回 `None`（静止零重绘基线）。
- 严格遵守 `docs/adr/0003-settings-window-boundary.md`（与 [宿主入口文件按职责拆分](../../implemented/architecture/2026-11-22-host-module-split.md)、[相框右键图片删除与移动](../../implemented/feature/2026-11-28-image-file-actions.md) 同守边界）：不改动 `config.toml`、`settings_ui.rs`，不启用 `display.show_filename` 与 `playback.pause_on_hover`，悬停期间自动轮播照常推进；同步更新 `README.md` 的 `## 操作` 与 `## 目录`。

## Alternatives considered

- **复用保留键 `display.show_filename` 并在设置窗增加开关** — 最强理由：配置与设置窗已有现成命名习惯，便于用户关闭。否决：直接违反 `docs/adr/0003-settings-window-boundary.md` 不升格历史 P1 键的边界，且产品要求默认始终生效的轻量悬停提示而非常驻文件名开关，并会额外扩张多实例热同步面。
- **在 `app_core::FrameCore` 中新增悬停状态或切换动画期目标视图字段** — 最强理由：核心统一持有状态，看似不必在宿主 `HostTransition` 另存目标路径。否决：核心按 [切换动画核心状态机](../../implemented/feature/2026-11-22-transition-animation-core.md) 与 [切换动画宿主骨架](../../implemented/feature/2026-11-22-transition-animation-host-directional.md) 刻意在 `TransitionCompleted` 才提交显示与记账；提前改 `core.view()` 会污染双击打开原图与删除锁定等已提交口径，而悬停计时纯属单扇可见画面的 GUI 展示态，留在宿主与独立纯逻辑库模块 `hover_path` 更干净。
- **仅靠 `egui` 的 `hover_pos()` 与 `Event::PointerGone` 判断离开，不接入 Win32 `WM_MOUSELEAVE`** — 最强理由：零 Win32 代码与进程级追踪状态，跨平台测试最简单。否决：在 Windows 无边框透明相框下，快速甩出透明外轮廓、他窗弹出遮挡后移开再恢复同像素坐标等情形中，`winit` 存在 `last_position` 同值过滤且无聚焦时可能延迟投递离开/进入重绘，容易导致胶囊卡死残留或失焦首入无响应；通过子类化 `TME_LEAVE` + `WAKEUP_CTX` 按需单次唤醒可从系统消息层根除残留而不引入任何轮询。
- **在 `next_frame_delay` 加入 16ms/50ms 常驻轮询以感知失焦悬停或中帧抑制** — 最强理由：无需帧尾 `sync_hover_path_suppression` 补重绘与子类化 `WM_MOUSEMOVE` 唤醒。否决：会直接击穿项目各专题共同维护的桌面静止零重绘基线，显著推高空闲功耗，因此采用「事件边缘按需唤醒 + 稳态 `None`」。

## Testing

- **纯逻辑集成测试**（`tests/hover_path.rs`，9 项；`tests/image_ops.rs`，17 项）：覆盖相对路径多级目录/根目录/Windows 大小写/正反斜杠/`\\?\` 与 `\\?\UNC\`/`.`/`..`/跨盘与同路径回退，单行省略左压缩、文件名中间省略、多字节 UTF-8 安全切分与短主名窄宽退化（`2025\a.png`、`a.png`、`2025\ab.png`），以及 `HoverRevealState` 全部时序（300ms 停留防微动重置、未满 300ms 取消、150ms 淡入、全显无唤醒、120ms 淡出、中途折返、抑制立即清零与解除重计）；同时确认共享 `parse_windows_path` 后 `image_ops` 17 项全部保持通过。
- **宿主内联单测与无头 UI 回归**（`src/bin/moe-frame/frame_ui.rs`、`snap_subclass.rs`、`ui_regressions.rs`，`MoeFrame` 目标共 41 项）：
  - `next_frame_delay` 单测钉住 `DwellUntil` 最早单次唤醒、`AnimateUntil` `<= 16ms` 短帧优先级与稳态 `HoverWakeup::None` 返回 `None`；
  - `Win32MouseLeaveState` 单测钉住 `MouseMoveAction`（`WM_MOUSEMOVE` 按需武装与进窗唤醒、窗内移动零多余唤醒）、`WM_MOUSELEAVE` 解除武装并置离开态、`on_drag_end`、`on_hide` 与 `reset` 复位；
  - 无头 UI 回归覆盖极简/内置画框/自定义相框图三种外观 `image_rect` 内外边界与严格裁剪、窄窗单行省略、极小窗与空状态跳过、胶囊落点无顶层拦截且左键拖动 / 原位双击（`Effect::OpenImage`）/ 右键菜单透传、切换动画期间立即切至目标新图且不打断显现（同时确认悬停不暂停自动轮播）、轻提示让位与到期重计 300ms、拖动/缩放/右键菜单/关闭隐藏到托盘的立即抑制复位、失焦悬停全显零重绘，以及快进快出竞态下 `win32_pointer_left = true` 不被同帧缓冲 `Event::PointerMoved` 覆盖并驱动淡出归零。
- **全量检查入口**（`powershell -File scripts/check.ps1` → `scripts/check.sh`）：
  - `cargo fmt --all -- --check`：通过（0 diff）。
  - `cargo clippy --all-targets -- -D warnings`：通过（0 warnings）。
  - `cargo test --all-targets`：32 个测试目标共 **594 passed / 0 failed / 0 ignored**（含 `hover_path` 9 项、`image_ops` 17 项、`MoeFrame` 41 项、`lib` 45 项、`app_core` 68 项等全绿）。
- **Windows 真机验收边界**：无头回归不替代操作系统消息分发与透明合成目检，实机条目汇总于 `real-machine-check-hover-relative-path.md`（覆盖失焦悬停、透明外轮廓快速划出与他窗遮挡不残留、三外观与高 DPI 裁剪观感、胶囊区域拖动/双击/右键透传、超长中文深层子目录省略与稳态 CPU 归零）。

## Consequences

- **收益**：在不新增任何配置项、不修改设置窗且严格守住静止零重绘基线的前提下，用户可在三种外观下对当前图（含切换动画目标新图）即停即看图库相对路径；并发轻提示、菜单与窗口手势自动让位且不拦截输入；失焦悬停与透明窗快速离开无残留；Windows 路径解析集中于 `image_ops`，Win32 追踪状态收敛于单锁 `HOVER_TRACK_STATE`。
- **代价与已知上限**：
  - `WM_MOUSEMOVE` / `WM_MOUSELEAVE` 与 `TrackMouseEvent` 追踪仅适配 Windows 宿主（依托既有 `snap_subclass.rs` 的 `HOVER_TRACK_STATE` 单锁状态）；`MoeFrame` 保持 Windows 桌面目标不变，若未来扩展非 Windows 平台需在窗口后端补对应离开追踪。
  - 若以后为 `HostTransition` 以外的路径引入新遮罩层或新悬浮弹出态（非 `egui::Popup`），须同步纳入 `FrameApp::hover_path_suppressed` 条件与帧尾 `sync_hover_path_suppression`。
  - 未执行 Windows 真机交互目检（留待按 `real-machine-check-hover-relative-path.md` 验收）。
