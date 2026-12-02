# Agent Note: 仓库卫生门禁、评审标准与发布前置校验

Status: implemented

## Problem

在多次专题实施与发布中（如 `v0.2.2` 与 `v0.2.4` 复盘），仓库的自动化检查只覆蓋了 `fmt` / `clippy` / `test`（见 [check-guardrail](2026-11-22-check-guardrail.md)），以下问题只能靠评审子代理人工盯防或发布时现场踩坑：

1. [GLOSSARY.md](../../../../GLOSSARY.md) 的 `_Avoid_` 词在多轮开发中反复靠临时脚本扫描仍漏到 review 返工；
2. [README.md](../../../../README.md) `## 目录` 与 `src/`、`src/bin/moe-frame/` 实际模块长期脱节；
3. `.agents/notes/` 的校验脚本仅靠代理手动触发，且仓库缺少专供 `/code-review` 使用的 `CODING_STANDARDS.md` 与第三方库边界备忘；
4. 发布阶段缺少版本锁与待验清单校验，曾出现旧 `MoeFrame.exe` 进程占锁（`os error 5`）导致版本错配产物发布，以及实机清单全未勾选即直接公布正式 Release。

## Decision

延续「唯一检查入口」原则，把可机械判定的规则直接扩入 `scripts/check.sh` 链条，把人工判断留给独立标准文档，并设独立的发布前检查脚本：

- **扩充 `scripts/check.sh` 与 `scripts/check.ps1`**：在 `cargo test --all-targets` 后调用 `scripts/check-repo-hygiene.py`，同时校验三项：
  1. `README.md` `## 目录` 必须涵盖 `src/*.rs`、`src/bin/moe-frame/*.rs` 与子模块目录；
  2. 核心交付文档（`README.md`、`CODING_STANDARDS.md`）与 `git diff` 新增行不得出现无歧义的严格避用词（自动豁免从本次删除行原样搬移的历史存量文本与元对照行）；
  3. 当运行环境同时具备 `npx` 与本机 `write-notes-like-deepseek` 脚本时串行跑完三项笔记校验；CI（GitHub Actions `windows-latest`）无本机全局技能目录时打印 `[skip]` 正常通过，并保留 `.github/workflows/check.yml` 原有纯文档跳过规则。
- **Git Bash Python 探测守卫**：优先验证 `python` 可真实执行 Python 3 再回退 `python3`，避开 WindowsApps 空桩（exit 49）。
- **本地快速 `pre-commit` 钩子**：本机 `.git/hooks/pre-commit` 仅运行 `cargo fmt --all -- --check` 与 `scripts/check-repo-hygiene.py --staged`，秒级拦住未格式化和增量术语违规，不重跑全量 Rust 编译。
- **判断性标准与三方边界分离**：新建 `CODING_STANDARDS.md` 专载单源状态、纯库与宿主边界、显式领域类型等判断标准；新建 `docs/dev-notes-egui-winit.md` 沉淀 `egui 0.37.0` / `winit 0.30.13` / Windows PowerShell 5.1 已知边界；在 `AGENTS.md` 约定新实机清单集中放入 `docs/checklists/`（原有根目录 `real-machine-check-*.md` 保持原位以免破坏 92 处历史链接）。
- **发布前置门禁 `scripts/release-check.ps1`**：发布前核对 `MoeFrame.exe` 占用锁、`Cargo.toml` 与 PE `FileVersion`/`ProductVersion` 一致性、构建时间不早于源码最新提交，并扫描 `needs-info` 工单与未勾选的实机清单（支持 `-Feature <slug>` 聚焦当期专题、`-AllowDraft` 仅放行草稿 Release）。

## Alternatives considered

- **把避用词检查做成全库零豁免硬扫描** — 否决：现有早期注释及测试路径夹具（如 `E:\壁纸`）存在大量历史文本，全量硬卡会把纯文档与既有模块连带阻断；改为核心文档全文 + 增量新增行检查，兼顾防新增污染与历史兼容。
- **将全局 `verify-notes` 脚本拷入仓库并移除 CI 的 `paths-ignore`** — 否决：历史决策明确要求纯文档修改不触发全量 Windows CI（见 [check-guardrail](2026-11-22-check-guardrail.md)），拷贝外部技能脚本也会带来多处同步负担；本机存在校验器时自动跑已足够守住提交前门禁。
- **把 `real-machine-check-*.md` 全部迁入 `docs/checklists/`** — 否决：当前仓库笔记与工单中共有 92 处链接指向根目录文件名，批量迁移收益低于改链风险，仅对新增清单约定新目录。

## Consequences

- **收益**：`README` 目录漂移、新增严格避用词、本机笔记格式错误与发布版本错配均可被脚本自动捕获；评审子代理可专注 `CODING_STANDARDS.md` 中的设计与竞态判断。
- **代价与上限**：`scripts/check.sh` 依赖环境具备可用的 Python 3；`.git/hooks/pre-commit` 属于本地仓库钩子，不会随 `git clone` 自动安装到新克隆目录；若未来启用必须过 CI 的笔记门禁，需把校验脚本或精简版纳入仓库。

## Verification

- `powershell -File scripts/check.ps1`：通过（`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --all-targets` 全部测试目标及 `scripts/check-repo-hygiene.py` 均 exit 0）。
- `bash .git/hooks/pre-commit`：通过（暂存态 `fmt` + `check-repo-hygiene.py --staged` + 74 篇笔记三线校验全部 exit 0）。
- `powershell -NoProfile -File scripts/release-check.ps1 -Feature hover-relative-path`：准确识别出运行中 `MoeFrame.exe` 进程锁、`hover-relative-path` 的 `needs-info` 工单与 21 项未勾实机清单并阻断（exit 1），且与 `Cargo.toml` / PE 版本 `0.2.4` 比对一致。
