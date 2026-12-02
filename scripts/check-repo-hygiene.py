#!/usr/bin/env python3
"""仓库卫生与机械规范校验：
1. README.md `## 目录` 模块清单与 src/、src/bin/moe-frame/ 实际模块同步校验；
2. GLOSSARY.md 严格避用词检查（默认检查关键文档及当前工作区/暂存区新增行）；
3. 本地若存在 write-notes-like-deepseek 校验脚本与 npx，则自动执行三项笔记校验。
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

STRICT_AVOID_TERMS: tuple[str, ...] = (
    "播放器",
    "相框皮肤",
    "边框图片",
    "异型框",
    "不规则边框",
    "播放列表",
    "洗牌袋",
    "上一张指针",
    "幻灯片",
    "翻页",
    "切歌",
    "设置窗口",
    "悬停条",
    "转场",
    "过渡动画",
    "磁吸",
    "窗口组",
    "编组",
    "靠边吸附",
    "自动吸边",
    "屏幕磁吸",
    "窗口号",
    "进程号",
    "锁定比例",
    "呈现管线",
    "窗口边框",
)

# 允许出现术语对照说明或路径夹具的元标记
META_EXEMPT_MARKERS: tuple[str, ...] = ("_Avoid_", "避用", "Avoid", "E:\\壁纸", "E:/壁纸")


def _run(cmd: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )


def check_readme_directory() -> list[str]:
    readme = ROOT / "README.md"
    if not readme.exists():
        return ["README.md 不存在"]
    text = readme.read_text(encoding="utf-8")
    m = re.search(r"## 目录\s+```text\s*(.*?)```", text, re.S)
    if not m:
        return ["README.md 缺少 `## 目录` 的 text 代码块"]
    block = m.group(1)

    errors: list[str] = []
    # 检查 src/ 顶层模块（排除 lib.rs / bin/，因为它们单独写明）
    src_dir = ROOT / "src"
    for entry in sorted(src_dir.iterdir(), key=lambda p: p.name):
        if entry.name in ("lib.rs", "bin"):
            continue
        if entry.is_file() and entry.suffix == ".rs":
            if entry.name not in block:
                errors.append(f"README.md `## 目录` 漏列库模块: src/{entry.name}")
        elif entry.is_dir():
            if f"{entry.name}/" not in block:
                errors.append(f"README.md `## 目录` 漏列库子模块目录: src/{entry.name}/")

    # 检查 src/bin/moe-frame/ 宿主模块
    host_dir = src_dir / "bin" / "moe-frame"
    if host_dir.exists():
        for entry in sorted(host_dir.iterdir(), key=lambda p: p.name):
            if entry.is_file() and entry.suffix == ".rs":
                stem = entry.stem
                if not re.search(rf"(?<![\w-]){re.escape(stem)}(?![\w-])", block):
                    errors.append(f"README.md `## 目录` 漏列宿主模块: src/bin/moe-frame/{entry.name}")
            elif entry.is_dir():
                if f"{entry.name}/" not in block:
                    errors.append(f"README.md `## 目录` 漏列宿主子模块目录: src/bin/moe-frame/{entry.name}/")
    return errors


def _scan_lines_for_avoid(lines_with_meta: list[tuple[str, int, str]]) -> list[str]:
    errors: list[str] = []
    for path_str, lineno, line in lines_with_meta:
        norm_p = path_str.replace("\\", "/")
        if norm_p in ("GLOSSARY.md", "scripts/check-repo-hygiene.py"):
            continue
        if any(marker in line for marker in META_EXEMPT_MARKERS):
            continue
        for term in STRICT_AVOID_TERMS:
            if term in line:
                # 若是外框，单独放行合法复合词（外框尺寸/外框总高）之外，这里 STRICT_AVOID_TERMS 未放裸“外框”以防大量误杀
                errors.append(f"{norm_p}:{lineno}: 命中严格避用词 `{term}` -> {line.strip()[:80]}")
    return errors


def check_glossary_avoid_terms(staged_only: bool) -> list[str]:
    targets: list[tuple[str, int, str]] = []

    # 1. 始终校验核心面向用户/评审文档全文
    for doc_name in ("README.md", "CODING_STANDARDS.md"):
        doc_path = ROOT / doc_name
        if doc_path.exists():
            for i, ln in enumerate(doc_path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                targets.append((doc_name, i, ln))

    # 2. 收集本次变更里删掉的整行内容，用于识别纯文件拆分/搬移时原样保留的历史行
    deleted_lines: set[str] = set()
    del_diff = _run(
        ["git", "diff", "--unified=0", "--no-color", "HEAD", "--", "src/", "tests/", "docs/", ".scratch/", ".agents/notes/"]
    )
    if del_diff.returncode == 0:
        for raw in del_diff.stdout.splitlines():
            if raw.startswith("-") and not raw.startswith("---"):
                deleted_lines.add(raw[1:])

    # 3. 扫描增量变更（暂存区或工作区相对于 HEAD 的新增行）
    diff_args = ["git", "diff", "--unified=0", "--no-color"]
    if staged_only:
        diff_args.append("--cached")
    else:
        diff_args.append("HEAD")
    diff_res = _run(diff_args + ["--", "src/", "tests/", "README.md", "CODING_STANDARDS.md", "AGENTS.md", "docs/", ".scratch/", ".agents/notes/"])
    if diff_res.returncode == 0:
        cur_file = ""
        cur_line = 0
        for raw in diff_res.stdout.splitlines():
            if raw.startswith("+++ b/"):
                cur_file = raw[6:].strip()
            elif raw.startswith("@@ "):
                m = re.search(r"\+(\d+)", raw)
                cur_line = int(m.group(1)) if m else 1
            elif raw.startswith("+") and not raw.startswith("+++"):
                content = raw[1:]
                if cur_file not in ("README.md", "CODING_STANDARDS.md") and content not in deleted_lines:
                    targets.append((cur_file, cur_line, content))
                cur_line += 1

    # 4. 扫描工作区未追踪的新增文本文件（非 staged 模式）
    if not staged_only:
        untracked = _run(["git", "ls-files", "--others", "--exclude-standard", "--", "src/", "tests/", "docs/", ".scratch/", ".agents/notes/"])
        if untracked.returncode == 0:
            for rel in untracked.stdout.splitlines():
                rel = rel.strip()
                if not rel:
                    continue
                fp = ROOT / rel
                if fp.is_file() and fp.suffix.lower() in (".rs", ".md", ".toml", ".ps1", ".sh", ".py"):
                    for i, ln in enumerate(fp.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                        if ln not in deleted_lines:
                            targets.append((rel, i, ln))

    return _scan_lines_for_avoid(targets)


def check_notes() -> list[str]:
    scripts_dir = Path(
        os.environ.get(
            "WRITE_NOTES_SCRIPTS_DIR",
            str(Path.home() / ".gemini" / "config" / "skills" / "write-notes-like-deepseek" / "scripts"),
        )
    )
    npx_bin = shutil.which("npx.cmd") or shutil.which("npx")
    if not scripts_dir.is_dir() or not npx_bin:
        print("[skip] 未检测到本机 write-notes-like-deepseek 校验脚本或 npx，跳过工程笔记校验")
        return []

    errors: list[str] = []
    verifiers = (
        "verify-agent-note-tree.ts",
        "verify-agent-note-format.ts",
        "verify-archived-agent-notes.ts",
    )
    for script_name in verifiers:
        script_path = scripts_dir / script_name
        if not script_path.exists():
            errors.append(f"缺少工程笔记校验脚本: {script_path}")
            continue
        res = _run([npx_bin, "tsx", str(script_path)])
        out = (res.stdout or "") + (res.stderr or "")
        for line in out.strip().splitlines():
            print(f"  [{script_name}] {line}")
        if res.returncode != 0:
            errors.append(f"{script_name} 校验失败 (exit={res.returncode})")
    return errors


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        try:
            sys.stdout.reconfigure(encoding="utf-8")
        except Exception:
            pass
    parser = argparse.ArgumentParser(description="MoeFrame repo hygiene checks")
    parser.add_argument("--staged", action="store_true", help="Pre-commit 模式：仅扫暂存区变更")
    parser.add_argument("--skip-notes", action="store_true", help="跳过笔记校验")
    args = parser.parse_args()

    all_errors: list[str] = []

    print("== check README directory map ==")
    all_errors.extend(check_readme_directory())

    print("== check GLOSSARY strict avoid terms ==")
    all_errors.extend(check_glossary_avoid_terms(staged_only=args.staged))

    if not args.skip_notes:
        print("== check agent notes (when local verifier exists) ==")
        all_errors.extend(check_notes())

    if all_errors:
        print("\nERROR: 仓库卫生检查失败:", file=sys.stderr)
        for err in all_errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print("仓库卫生检查通过")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
