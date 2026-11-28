# Agent Note: 相框右键图片删除与移动

Status: implemented

## Problem

在相框轮播收藏图时，用户看到不想要或需要归类的图片，必须先开设置窗、打开所在文件夹，再到资源管理器里定位并删除或拖移；手动移走文件后，内存图库也不会立即剔除该图并切换下一张。我们需要在相框内提供高频「删除图片」与「移动图片」能力，同时守住四条既有约束：不把低频配置项重新塞回右键菜单、不引入键盘误触删图、不因单张移走破坏随机模式的本轮进度，也不打破桌面静止零重绘与多实例全局同步口径。

## Decision

### 右键菜单增补与托盘边界

- 本决定对 [菜单与设置窗职责再分工](../../implemented/feature/2026-11-22-menu-settings-split.md)（及 [全局同步、托盘与自启收尾](../../implemented/feature/2026-11-23-sync-tray-autostart-closeout.md) 中的菜单构成口径）作显式增补，不改写旧笔记 `Decision`：相框右键菜单仅在有图显示（`View::Showing`）时，于「暂停 / 播放」之后用分隔线包夹新增两项——「移动图片」子菜单与醒目红色的「删除图片」；无图空状态完全隐藏这两项及多余分隔线。
- 托盘右键菜单保持既有精简结构，不增加图片文件操作；不新增 `Delete` 等键盘快捷键；常用移动目录的维护仅在设置窗进行，不重开右键配置入口。

### 行为核心移除与目标图锁定

- 播放序列与核心通过 `Playlist::remove` 和 `app_core::Intent::ImageRemoved { path }` 处理当前图从磁盘移走：仅从内存图库 `items`、洗牌袋 `bag` 与本轮进度 `seen` 中剔除该单条路径。
- 严格遵守 `docs/adr/0002-persist-round-and-history.md`：随机模式下剔除单张图不得清空其余本轮进度；历史记录原样保留，回看时自动跳过不在图库中的路径。顺序模式切向被移除路径的原自然序后继；随机模式从剩余未看中抽取；移除图库最后一张图后进入 `View::Empty` 并产出 `Effect::ClearResumeState`（同时由宿主清空纹理、在飞加载与动画状态）。新图提交显示时重新计满一个轮播间隔。
- 无论移动目标是否为当前图库的子目录，移动成功后一律从本次内存图库剔除并立即切下一张，下次重扫或重启时再按磁盘实况生效。
- 右键触发「删除图片」或「移动图片」的瞬间，宿主立即锁定当下核心已提交显示的图片路径，并在文件夹选择框、同名冲突框或文件操作期间挂起自动轮播推进，确保结果始终作用于触发时看到的那张图。

### 无 GUI 图片文件操作接缝与跨盘回退

- 共享库新增 `src/image_ops.rs`（`pub mod image_ops;`），将 OS 交互收拢为单一最小 3 原语 trait `ImageOpsHost`（`move_to_recycle_bin`、`resolve_conflict`、`report_error`），业务规则全部在无 GUI 环境下可测：
  - 目标目录不存在或非目录时直接返回错误，绝不自动创建目录，且保留当前图与配置条目。
  - 原地检测对原图父目录与目标目录做规范化比较（Windows 大小写不敏感、容忍末尾分隔符与路径前缀差异）；同一目录返回原地无操作结果，不移文件、不切图，由宿主给出轻提示「图片已在目标目录中」。
  - 同名冲突调用 `resolve_conflict` 执行「覆盖」「自动重命名」（`stem (1).ext`、`stem (2).ext`…；无扩展名为 `name (1)`）或「取消」。
  - 移动执行优先原子 `rename`；遇 `CrossesDevices` 或 Windows 错误码 `17` 时，自动回退为两段式安全移动：「在目标目录以 `create_new` 创建临时文件并 `sync_all` 落盘 → `rename` 原子替换/就位 → 删除源文件」。任一步骤失败均清理临时文件并保留源文件，并通过 `MoveFileBackend` 接缝在自动化测试中稳定覆盖。
  - 常用目录展示名由独立纯函数 `format_move_target_labels` 计算：优先取去首尾空白后的非空别名；无别名取末尾文件夹名（根目录回退完整路径）；2 条及以上无别名条目末尾文件夹名大小写不敏感相同时，自动拼接上一级目录名（`父目录 / 文件夹名`）消歧。

### Windows 原生宿主适配与 ComCtl32 v6 Manifest

- 宿主模块 `src/bin/moe-frame/image_actions.rs` 实现 `ImageOpsHost`：
  - **回收站删除**：调用 `SHFileOperationW`（`FO_DELETE`，`fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16`），复用已有 `Win32_UI_Shell` feature，零新增第三方 crate。入参必须为绝对路径、剥离 `\\?\` 扩展前缀（`\\?\UNC\` 还原为 `\\`）、构造双空结尾 UTF-16；判错检查返回值 `!= 0 || fAnyOperationsAborted != 0`，不使用 `GetLastError`。
  - **同名冲突三按钮弹窗**：调用 `TaskDialogIndirect`（`TDF_ALLOW_DIALOG_CANCELLATION`、`TD_WARNING_ICON`，父句柄为相框 `hwnd`），提供「覆盖」「自动重命名」「取消」三个自定义按钮，按 Esc 或关闭对话框均返回 `Cancel`。`Cargo.toml` 仅在 `windows-sys` 追加 `Win32_UI_Controls` feature。
  - **ComCtl32 v6 Manifest**：`build.rs` 在既有 `winresource` 块中通过 `set_manifest` 嵌入仅声明 `Microsoft.Windows.Common-Controls` `6.0.0.0` 的最小 manifest；**严禁在 manifest 中写入 `<dpiAware>`**，以免干扰 winit 运行时 DPI 策略，且不叠加 `/MANIFEST:EMBED` 以免产生 `CVT1100` 重复资源冲突。因缺少 ComCtl32 v6 manifest 会导致加载 `comctl32.dll` v5.82 并在 exe（含 `cargo test` 的二进制测试目标）启动瞬间崩于 `0xC0000139 (STATUS_ENTRYPOINT_NOT_FOUND)`，Windows 下 `resource.compile()` 失败必须显式报错而不再静默吞掉。
  - **错误反馈与日志**：删除或移动失败时保持当前图与图库不变，经 `report_error` 将时间戳、操作类型、源/目标路径与错误原因写入 `moe_frame.log`，并弹出 `MessageBoxW(hwnd, ..., MB_OK | MB_ICONERROR)`。

### 配置、多实例热同步、设置窗与 1.5 秒轻提示

- `config.toml` 全局段新增有序 `[[move_targets]]`（`MoveTarget { path, alias }`），缺失段时默认为空以保持老配置向后兼容；解析执行字段级修复（丢弃非表/缺空路径坏项、清除非法或纯空白别名、按大小写不敏感规范化路径去重保留先出现项并保留未知键）。写回走 `ConfigStore::set_move_targets`（底层重读磁盘仅改单键，不覆写实例段或其他全局键）；`GlobalSettings` 与 `reload_globals` 纳入 `move_targets`，多开相框骑既有唤醒帧只读热同步，不新增常驻定时器。通过「选择其他目录…」移动成功后，按路径去重自动追加至末尾并落盘。
- 设置窗外层套 `egui::ScrollArea::vertical()` 防条目增多后在小屏截断；「常用移动目录」区块的添加、编辑别名、上移、下移、删除统一接入 [设置窗会话层](../../implemented/feature/2026-11-21-settings-session.md) 的 `Picks -> SessionAction` 通道，即时落盘且外部热同步按规范化路径对齐别名草稿、不覆盖远端改动；`PickMoveTarget` 沿用选文件夹与重扫同规的待结算否决语义。严守 `docs/adr/0003-settings-window-boundary.md`，不升格未生效的 `pause_on_hover` 与 `show_filename`。
- 删除成功（「已移入回收站」）、移动成功（「已移动到 <目标名>」）与原地无操作（「图片已在目标目录中」）在画面区域 `image_rect` 底部居中绘制半透明深色圆角轻提示，持续 1500ms（极简、内置画框、自定义相框图下均清晰且不溢出异形轮廓）。帧尾 `next_frame_delay` 纳入 `toast_deadline_ms`，仅在有效期内按截止时刻预约单次唤醒，到期清除轻提示后恢复静止零重绘基线。

## Alternatives considered

- **用 `IFileOperation`（COM）替代 `SHFileOperationW` 执行回收站删除** — `IFileOperation` 是微软推荐的 Vista+ 接口，支持更细粒度的回调与长路径支持。但项目锁定的 `windows-sys = "=0.61.2"` 不生成 COM vtable/投影封装，采用它需手写大量 `unsafe` COM 虚表或引入重型 `windows` crate 推高编译成本与单文件体积；`SHFileOperationW` 复用已有 `Win32_UI_Shell` feature 零新增依赖，并通过绝对路径与剥离 `\\?\` 规则可控，因此选用 `SHFileOperationW`。
- **用 egui 自绘冲突弹窗或复用 `MessageBoxW`（是/否/取消）替代 `TaskDialogIndirect`** — 两者均无需嵌入 ComCtl32 v6 manifest。但 egui 自绘弹窗受限于无边框异形相框自身窗口尺寸（窄竖图下放不下三按钮确认框），且需额外侵入输入状态机；`MessageBoxW` 固定「是 / 否 / 取消」无法直白区分「覆盖」与「自动重命名」，误操作成本高。嵌入不含 `<dpiAware>` 的最小 ComCtl32 v6 manifest 即可直接启用原生 `TaskDialogIndirect`，因此选用原生三按钮任务对话框。
- **跨盘回退直接 `fs::copy` 到最终目标路径再删源** — 代码路径更短，无需管理临时文件。但在覆盖同名文件或磁盘空间不足/中途中断时，直接写最终路径会截断或损坏已有目标文件并留下半成品。两段式临时文件写入 + `sync_all` + 原子 `rename` 替换到位再删源可保证失败不丢源、不留脏目标，因此不采用直接覆盖复制。
- **删除或移动后触发全库重扫或重置随机本轮进度** — 全库重扫可立即与磁盘保持完全一致（含移入图库子目录的新路径）。但全库扫描会引入卡顿，且重置随机洗牌会破坏 `docs/adr/0002-persist-round-and-history.md` 的跨图防重复保证，移入子目录后立刻再次抽到同一张图也违背整理直觉，因此采用单路径内存剔除。
- **删除前弹二次确认框，或新增 `Delete` 键盘快捷键** — 二次确认更保守，快捷键在看图器中常见。但相框主打高频边看边整理，每次确认显著拉长路径；而免确认叠加键盘 `Delete` 极易在切换窗口时误触删图。因此采用「仅右键菜单 + 分隔线隔离 + 醒目红字 + 进回收站可还原」的折中方案。

## Testing

- **自动化测试设计**：覆盖 5 条高层接缝——① `tests/playlist.rs` 与 `tests/app_core.rs`（顺序/随机剔除切图、随机保留其余本轮进度、历史原样保留自动跳过、末图回空态清续播、失效在飞加载/动画收尾）；② `tests/image_ops.rs`（真实临时目录 + 模拟 `ImageOpsHost` + `MoveFileBackend`，覆盖回收站成败、目录不存在不建目录、原地判定、三选一同名冲突含连续 `(1)`/`(2)` 与无扩展名、跨卷两段回退与各步失败保底、展示名消歧与大小写不敏感去重）；③ `tests/config.rs`、`tests/config_sync.rs`、`tests/global_sync.rs`（`[[move_targets]]` 读写往返、老配置兼容、坏项字段修复、单点写回不覆写实例段、只读热同步）；④ `tests/settings_session.rs`（常用目录增删改别名排序动作、外部热同步基线对齐及与路径/秒数草稿否决语义回归）；⑤ `src/bin/moe-frame/ui_regressions.rs` 与 `frame_ui.rs` 单测（右键菜单显隐与子菜单文案、轻提示绘制与 1.5 秒到期消失、唤醒裁决回归静止零重绘）。
- **自动化与静态验证结果**：
  - `cargo fmt --check`：通过（0 diff）。
  - `cargo clippy --all-targets -- -D warnings`：通过（0 warnings）。
  - `cargo test --all-targets`：536 passed / 0 failed / 0 ignored（共 30 个测试套件；含 `MoeFrame` 二进制测试目标 24 条正常拉起以验证 ComCtl32 v6 manifest 绑定、`config` 47 条、`image_ops` 14 条、`app_core` 68 条、`playlist` 30 条、`settings_session` 35 条、`global_sync` 5 条、`config_sync` 16 条）。
  - 环境与入口：`scripts/check.ps1` 自动定位 Git Bash 调起唯一检查脚本 `scripts/check.sh` 运行全部三项检查全绿。
  - 双轴审查（Spec 轴与 Standards 轴）：全部代码、测试与文档改动审查通过，0 阻塞问题。
  - 工程笔记校验脚本（仓库根运行）：`verify-agent-note-tree.ts`、`verify-agent-note-format.ts`、`verify-archived-agent-notes.ts` 全库 69 篇笔记均以退出码 0 通过（含本篇及 `2026-11-22-menu-settings-split.md`）。
  - Windows 实机验收：`cargo build --release --bin MoeFrame --locked` 产物已由用户按 `real-machine-check-image-file-actions.md` 完成真机验证通过。

## Consequences

- **收益**：用户可在相框右键直接将当前图移入回收站或一键移动至常用分类目录，多开相框共享同一套常用目录并实时热同步，不引入常驻轮询或空闲重绘；跨盘移动、同名冲突与目录缺失均有明确保护与日志落盘。
- **代价与已知上限**：
  - **SMB 网络共享与无回收站卷退化**：Windows `SHFileOperationW` 配合 `FOF_ALLOWUNDO | FOF_NOCONFIRMATION` 在无回收站的卷（如 SMB 共享、部分 FAT32/exFAT 可移动介质）上会按 OS 语义退化为直接永久删除且无二次弹窗。若后续出现面向网络共享图库的高频诉求，必须重访此边界（如探测卷回收站支持并在不支持时补弹确认框）。
  - **ComCtl32 v6 Manifest 构建硬约束**：Windows 二进制（含测试目标）强依赖 `build.rs` 成功嵌入 ComCtl32 v6 manifest 才能解析 `TaskDialogIndirect`；未来维护 `build.rs` 时不得吞掉 `winresource` 编译错误，也不得在 manifest 中加入 `<dpiAware>`，否则会破坏 winit DPI 行为。
  - **超长路径（>260 字符）限制**：因 `SHFileOperationW` 拒绝 `\\?\` 扩展前缀，删除前剥离前缀后仍受传统路径长度限制；若未来需支持超长路径移入回收站，需重访升级至 `IFileOperation`。
  - **菜单构成维护约束**：相框右键菜单相对 2026-11-22 方案在有图时多出 2 项，仅服务于当前图片高频文件整理；其他低频功能继续严格收归设置窗。
  - **平台范围**：`ImageOpsHost` 的原生回收站与三按钮任务对话框适配仅覆盖 Windows 平台。
