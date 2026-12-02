# Agent Note: 拆分超 45KB 模块 `src/config/` 与 `ui_regressions/`

Status: implemented

## Problem

在近期多轮会话复盘中，原 `src/config.rs`（[现拆为 src/config/](../../../../src/config/)）增长至 1,719 行（65,219 字节），原 `src/bin/moe-frame/ui_regressions.rs` 增长至 2,179 行（84,501 字节），均已超过上下文读取插件 `Billion-Context Read Quota Guard (host-45k)` 的 46,080 字节单文件上限。每次整文件读取都会触发 Hook 拒绝与切片重试，且后续编辑后的重读和上下文占用迅速放大。

## Decision

延续 [宿主入口文件按职责拆分](2026-11-22-host-module-split.md) 的机械拆分纪律，保持外部接口、公开可见性与行为 100% 不变，将两份大文件拆为目录模块，确保每个子文件体积落在 15–32 KB 区间：

- **`src/config/`（取代原 `src/config.rs`）**：
  - `mod.rs`（约 15.6 KB）：模块注释、配置常量、`parse_interval_draft`、配置结构体/枚举、`MoveTarget` 规范化/去重公开辅助函数、`Config` 结构与 `pub use store::ConfigStore;`；
  - `store.rs`（约 18.8 KB）：`ConfigStore` 读/改/写与跨进程 `<config>.lock` 共享/排他锁、同目录临时文件原子替换；
  - `repair.rs`（约 31.8 KB）：`parse_document` 与全部 TOML 字段级校验、修复及旧配置向 `[[instances]]` 迁移逻辑（对模块内 `pub(super)` 可见）。
- **`src/bin/moe-frame/ui_regressions/`（取代原 `ui_regressions.rs`）**：
  - 同步更新 `src/bin/moe-frame.rs` 中 `#[path = "moe-frame/ui_regressions/mod.rs"]` 指向新目录入口；
  - 拆为 `mod.rs`、`harness.rs`（19 个 `pub(super)` 无头测试辅助函数）、`frame_basics.rs`（基础右键/托盘/层级/清屏/图片动作 8 个测试）、`edge_dock.rs`（贴边停靠 6 个测试）、`hover_path_display.rs`（悬停相对路径显示/裁切/透传 4 个测试）与 `hover_path_lifecycle.rs`（状态让位/切换/Win32 离窗 4 个测试），原 22 个 `#[test]` 与注释全部保留。

## Alternatives considered

- **维持单文件并靠阅读工具手工传 `StartLine`/`EndLine` 切片** — 最强理由：零文件移动、无 git rename diff 噪声。否决：实测历史会话中 `config.rs` 已连续两次因默认整读撞 45KB 拦截，且 `ui_regressions.rs` 每加新专题都在继续膨胀，单文件继续增长只会恶化上下文开销。
- **一并拆分 `tests/app_core.rs`（69.5 KB）或抽取新的设置持久化抽象** — 否决：与本次机械减负目标无关，控制变更范围仅收口两个最突出的生产/宿主模块超标文件。

## Consequences

- **收益**：`src/config/` 与 `ui_regressions/` 下所有单文件均降至 `<= 32 KB`，彻底消除 45KB 读上限拦截，并让后续测试与配置改造有清晰专题落点。
- **代价与上限**：`src/config` 内部协调 helper 可见性由私有放宽为 `pub(super)`；若 `repair.rs`（当前 31.8 KB）继续追加配置迁移逻辑，逼近 40 KB 时应将旧版迁移再独立为 `migrate.rs`。

## Verification

- 拆出后通过 Python 核验：`src/config/` 64 个函数与 201 行注释、对外 `pub` 签名与原文件完全一致；`ui_regressions/` 22 个 `#[test]` 名称与 80 行注释完全一致。
- 全套 `cargo fmt --check`、`cargo clippy --all-targets -D warnings`、`cargo test --all-targets` 与仓库卫生校验由唯一入口 `scripts/check.ps1` 统一验证。
