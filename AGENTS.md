## Agent skills

### Issue tracker

Issues and specs live as markdown files under `.scratch/<feature-slug>/`. See `docs/agents/issue-tracker.md`.

### Triage labels

Five canonical roles, each label string equal to its name: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain & standards docs

- Single-context glossary & ADRs: root `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.
- Review & judgement standards: `CODING_STANDARDS.md`.
- Third-party GUI/Win32 gotchas: `docs/dev-notes-egui-winit.md`.
- New real-machine checklists go under `docs/checklists/` (existing root `real-machine-check-*.md` stay in place for link compatibility).

### 代码地图

宿主入口 `src/bin/moe-frame.rs`（main 与装配），宿主行为按职责在 `src/bin/moe-frame/` 分模块；可复用逻辑在 `src/` 的库里，`tests/` 直接引用。改动前先看 `README.md` 的目录段；`src/config/` 与 `src/bin/moe-frame/ui_regressions/` 为子模块目录，新增模块同步更新 `README.md` `## 目录`。

### 检查与环境

- 唯一逻辑入口是 `scripts/check.sh`（fmt + clippy `-D warnings` + `test --all-targets` + 仓库卫生/术语/目录/条件笔记校验），CI 跑同一套。不要另建第二套检查命令，直接扩这个脚本。
- Windows 默认 PowerShell 5.1（不支持 `&&`，用 `;` 或换行；本地搜索优先 `rg` 或 `git grep`）；运行检查请用 `powershell -File scripts/check.ps1`（自动定位 Git Bash 调起 `check.sh`，避免 bare `bash` 命中空 WSL）。
- 构建或发布正式版前先跑 `powershell -File scripts/release-check.ps1` 核对版本、进程锁与未验清单状态。

### 并行协作与分支卫生

- 使用 `/swarm` 派发隔离 `share` 工作区任务时，若后台 worker 无终端免批权限，只写代码与静态自检，由主工作区集成者统一跑检查与提交，避免卡死在权限等待。
- 特性分支合入 `main` 后及时清理已合并的本地特性分支与临时 worktree。
