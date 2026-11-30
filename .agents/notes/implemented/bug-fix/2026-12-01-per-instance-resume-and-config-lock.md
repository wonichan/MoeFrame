# Agent Note: 续播状态迁入实例段与配置跨进程互斥原子写回

Status: implemented

## Problem

多开相框（如实机同时运行 1 号与 2 号实例、各自指向不同图库）在电脑重启后恢复启动时，会重新从图库开头播放，而非接着上次进度继续、跳过本轮已显示图片。

根因由两部分叠加：
1. **续播状态误放全局段**：[2026-11-23-multi-instance-identity-config.md](../feature/2026-11-23-multi-instance-identity-config.md) 当时只把 `image_folder` 与 `window` 拆进 `[[instances]]`，将 `current_image` / `round_seen` / `history` 留在全局 `[general]`；后续 [2026-11-23-sync-tray-autostart-closeout.md](../feature/2026-11-23-sync-tray-autostart-closeout.md) 将其排除出全局同步却未迁入实例段。结果双开时任一实例切图都会覆写唯一的 `[general]` 续播状态；重启后，非最后写入者发现 `current_image` 不在自己图库内（顺序模式按自然序后继落回首图、随机模式清空 `round_seen` 重开新一轮），且 1 号首图落盘还会反手覆写 2 号旧状态，导致两扇同时从头开始。
2. **并发读改写无锁且原地截断写**：`ConfigStore::update` 先读后写无跨进程互斥锁，`write` 用 `fs::write` 原地截断覆写。重启恢复同时拉起多实例或同间隔轮播临近触发时，后完成写入的实例会回滚先写者的最新字段（并发探针实测丢更新），读取侧也存在观察到半写文件的风险。

## Decision

- **续播状态按实例段隔离**（覆写 [2026-11-23-multi-instance-identity-config.md](../feature/2026-11-23-multi-instance-identity-config.md) 中「续播状态留在 `[general]`」的决定，保持 [2026-11-21-resume-state.md](../feature/2026-11-21-resume-state.md) 的三字段语义与 ADR-0002 不变）：
  - `src/config.rs` 新增 `ResumeConfig`（`current_image` / `round_seen` / `history`），挂到 `InstanceConfig.resume` 与 `Config.resume`（与 `image_folder` / `window` 一致，`Config.resume` 恒为本实例段视图），从 `GeneralConfig` 移除这三字段。
  - `ConfigStore::save_resume_state` 只经 `instance_table_mut(document, number)` 写回本实例段；空 `round_seen` / `history` 移键保持文件整洁。`ConfigSync::resume_data` 改为读 `config.resume`；`ConfigStore::reload_globals` 天然不再触碰任何续播字段。
  - **一次性旧配置迁移**：`parse_document` 检测到 `[general]` 存在任一旧续播键时，按既有字段级修复规则提取并清除 `[general]` 中的旧键（标记 `repaired` 写回）；若有合法内容，优先按 `current_image` 所属图库（规范化路径最长前缀）迁入对应空续播实例段，无匹配时回退 1 号段（兼容单实例老配置与测试），仍无则回退当前实例段。
- **跨进程文件锁 + 同目录原子替换写回**：
  - `ConfigStore::update` 在重读磁盘之前对同目录 `<config>.lock` 持标准库独占锁（`File::lock`），覆盖整个「重读 → 重解析 → 单点修改 → 写回」临界区；`load_for_instance` 与 `reload_globals` 在读取阶段持共享锁（`File::lock_shared`，读完立即释放，避免与修复写回的独占锁自锁）。
  - `ConfigStore::write` 改为同目录唯一临时文件写入、`flush` 后 `fs::rename` 原子替换目标文件（Windows 遇 `PermissionDenied` 且目标非目录时做最多 6 次 5ms 退避重试，失败清理临时文件并沿原口径向 `ConfigSync` 报错记日志）。

## Alternatives considered

- **为每个实例拆独立续播状态文件（如 `resume-<N>.toml`）**：可以彻底避开多实例竞争 `config.toml`，但违背「一份 `config.toml` 承载配置、可手改可排查」的现有契约，且不能解决多实例同时改几何/`running` 标记时的 `config.toml` 丢更新问题；因此仍收敛在 `[[instances]]` 内并用文件锁一并根治并发写竞态。
- **把续播状态按图库路径哈希存全局表（`[library_resume."..."]`）**：同图库单开时换目录也能记住旧目录进度，但双开指向同一图库时仍会互相覆盖，且不符合实例段隔离模型；不采纳。
- **只迁入实例段、不加文件锁**：能修掉单线程/串行切换时的覆盖，但并发探针已实证 2 线程同时 `update` 仍丢更新（重启恢复与同间隔切图都会撞上）；必须连锁与原子写一起落地。

## Consequences

- **收益**：多开重启后每扇相框独立恢复各自的当前图、本轮进度与历史（顺序与随机模式均不从头再来）；多实例并发写 `config.toml` 不再丢更新或撕裂读；旧版 `[general]` 续播配置升级首启自动无损迁移并清理旧键。
- **代价**：配置目录旁多出一个轻量级 `<config>.lock` 锁文件（与既有的 `instance-<N>.lock` 同目录）；`Config.general.{current_image, round_seen, history}` 迁移为 `Config.resume.{current_image, round_seen, history}`。
- **验证与风险**：已在 `tests/config.rs`（双实例隔离、旧 `[general]` 迁入匹配实例、并发写不丢更新）与 `tests/config_sync.rs`（双开顺序/随机模式模拟重启端到端续播）补齐回归测试；旧版双开用户首次升级前，尚未被最后写入者覆盖掉的那扇相框进度可由迁移保留，另一扇在升级前已被旧版覆写丢失的进度需在升级后首次完整保存起生效。
