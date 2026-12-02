# 第三方库与宿主边界备忘（egui / winit / Windows）

记录本仓库当前固定版本依赖的已踩边界事实与无头测试注入点，供实现与排错时快速查阅，避免反复翻 `.cargo/registry/src`。

## `egui` 0.37.0

- **无 `Context::is_pointer_over_area()`**：在 `0.37.0` 中不要调用该方法；判断指针是否命中交互层请使用 `ctx.layer_id_at(pos)` 与 `!ctx.egui_is_using_pointer()`。
- **无头测试余量重绘帧**：使用 `eframe::Frame::_new_kittest()` / `Context::run_ui` 做回归断言时，部分交互或请求重绘会带出额外 1 帧 `repaint_delay == 0ns` 的余量帧；测试静止零重绘（`repaint_delay > Duration::ZERO` 或休眠态）时应允许排空首帧余量后再做断言。
- **事件与胶囊透传**：纯只读绘制层不要占用交互响应；若需要左键拖动、双击打开与右键菜单全透传，仅用 `painter` 绘制并确保控件层未拦截指针。

## `winit` 0.30.13 与 Win32 子类化

- **模态拖动/缩放消息序**：原生边框外拖放走 `SetWindowSubclass`（`WM_MOVING`、`WM_EXITSIZEMOVE`、`WM_CANCELMODE`、`WM_MOUSELEAVE`）。注意 `WM_MOUSELEAVE`（与焦点/遮挡变化）可能与同帧缓冲的 `egui::Event::PointerMoved` 乱序到达，须以 Win32 状态机时序为权威，不能被过时 `PointerMoved` 覆盖清除。
- **无头回归中的 `hwnd == 0` 注入点**：测试环境下 `FrameApp::hwnd` 默认为 `0`，Win32 离窗追踪或 `SetWindowPos` 等原生分支依赖句柄或注入测试字段（如在回归测试中赋值虚拟 `hwnd` 并传入模拟 `win32_pointer_left` 状态）。

## Windows 工具链与环境约定

- **默认 Shell 为 PowerShell 5.1**：不支持 `&&` 链式连接，多条命令请用 `;` 或换行分隔；本地检查统一用 `powershell -File scripts/check.ps1`（自动定位 Git Bash 调起 `scripts/check.sh`，避免 bare `bash` 命中空 WSL）。
- **增量编译关闭**：因 Windows 下 `target/debug/incremental` 偶发 `拒绝访问 (os error 5)`，[scripts/check.sh](scripts/check.sh) 与 `.cargo/config.toml` 已全局关闭 dev/test 增量编译。
