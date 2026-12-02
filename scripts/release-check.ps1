<#
.SYNOPSIS
MoeFrame 发布前置门禁：校验进程锁、Release 二进制版本一致性与实机验收状态。

.DESCRIPTION
在执行 `gh release create` 或手工分发 `target\release\MoeFrame.exe` 前运行：
1. 检查是否仍有 `MoeFrame.exe` 进程运行（避免 `cargo build --release` 报 `os error 5` 占锁并误传旧产物）；
2. 核对 `Cargo.toml` 版本与 `target\release\MoeFrame.exe` 的 PE FileVersion/ProductVersion 一致；
3. 核对 `target\release\MoeFrame.exe` 构建时间是否不早于最近一次非纯文档提交时间；
4. 检查 `.scratch\*\issues\*.md` 中的 `needs-info` 工单与实机检查清单中的未勾选 `[ ]` 项。
若仍有未验项，默认退出非零并提示仅能发 Draft Release（或加 `-AllowDraft` 显式放行）。
#>
param(
    [string]$Feature,
    [switch]$AllowDraft,
    [switch]$SkipDirtyCheck
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$failures = @()
$warnings = @()

# 1. 检查运行中进程
$procs = Get-Process -Name 'MoeFrame' -ErrorAction SilentlyContinue
if ($procs) {
    $pids = ($procs | ForEach-Object { $_.Id }) -join ', '
    $failures += "检测到正在运行的 MoeFrame.exe (PID: $pids)，会锁定 target\release\MoeFrame.exe 导致重新编译失败或误发旧二进制。请先退出所有相框。"
}

# 2. 检查工作区是否有未提交源码改动
if (-not $SkipDirtyCheck) {
    $dirtyCode = git status --porcelain -- src/ tests/ Cargo.toml Cargo.lock build.rs scripts/
    if ($dirtyCode) {
        $warnings += "src/tests/Cargo/scripts 存在未提交改动，请确认后再打 tag/发布。"
    }
}

# 3. 核对 Cargo.toml 版本与 target\release\MoeFrame.exe 版本
$cargoRaw = Get-Content 'Cargo.toml' -Raw -Encoding UTF8
$verMatch = [regex]::Match($cargoRaw, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $verMatch.Success) {
    $failures += "无法从 Cargo.toml 解析 version。"
    $cargoVersion = ''
} else {
    $cargoVersion = $verMatch.Groups[1].Value
}

$exePath = Join-Path $RepoRoot 'target\release\MoeFrame.exe'
if (-not (Test-Path $exePath)) {
    $failures += "未找到 $exePath，请先运行: cargo build --release --bin MoeFrame --locked"
} else {
    $exeItem = Get-Item $exePath
    $verInfo = $exeItem.VersionInfo
    $fileVer = ($verInfo.FileVersion -replace '\.\d+$', '') # e.g. 0.2.4.0 -> 0.2.4 if 4-part, fallback exact check
    Write-Host "Cargo.toml version : $cargoVersion"
    Write-Host "MoeFrame.exe FileVersion   : $($verInfo.FileVersion)"
    Write-Host "MoeFrame.exe ProductVersion: $($verInfo.ProductVersion)"
    Write-Host "MoeFrame.exe LastWriteTime : $($exeItem.LastWriteTime)"

    $verMatches = ($verInfo.ProductVersion -eq $cargoVersion) -or ($verInfo.FileVersion -eq $cargoVersion) -or ($verInfo.FileVersion -eq "$cargoVersion.0")
    if ($cargoVersion -and -not $verMatches) {
        $failures += "PE 版本不一致: Cargo.toml=$cargoVersion, MoeFrame.exe FileVersion=$($verInfo.FileVersion) / ProductVersion=$($verInfo.ProductVersion)。请重新构建 release。"
    }

    # 检查构建时间是否早于最近源码/Cargo提交
    $lastCodeCommitTs = git log -n 1 --format=%ct -- src/ Cargo.toml Cargo.lock build.rs
    if ($lastCodeCommitTs) {
        $commitTime = [DateTimeOffset]::FromUnixTimeSeconds([long]$lastCodeCommitTs).LocalDateTime
        if ($exeItem.LastWriteTime -lt $commitTime) {
            $failures += "target\release\MoeFrame.exe 构建时间 ($($exeItem.LastWriteTime)) 早于最近源码/配置提交 ($commitTime)，产物可能已过期。"
        }
    }
}

# 4. 检查 needs-info 工单与未勾选的实机检查清单
$targetIssues = @()
$historicalIssues = @()
Get-ChildItem '.scratch\*\issues\*.md' -ErrorAction SilentlyContinue | ForEach-Object {
    $content = Get-Content $_.FullName -Raw -Encoding UTF8
    if ($content -match '(?m)^(?:\*\*)?Status:(?:\*\*)?\s*needs-info\b') {
        $rel = $_.FullName.Replace("$RepoRoot\", '')
        if ($Feature -and ($rel -like ".scratch\$Feature\*" -or $rel -like "*\.scratch\$Feature\*")) {
            $targetIssues += $rel
        } elseif (-not $Feature) {
            $targetIssues += $rel
        } else {
            $historicalIssues += $rel
        }
    }
}

$targetChecklists = @()
$historicalChecklists = @()
$checklistFiles = @()
$checklistFiles += Get-ChildItem 'real-machine-check-*.md' -ErrorAction SilentlyContinue
if (Test-Path 'docs\checklists') {
    $checklistFiles += Get-ChildItem 'docs\checklists\*.md' -ErrorAction SilentlyContinue
}
foreach ($cf in $checklistFiles) {
    $uncheckedCount = ([regex]::Matches((Get-Content $cf.FullName -Raw -Encoding UTF8), '(?m)^\s*-\s+\[\s\]\s+')).Count
    if ($uncheckedCount -gt 0) {
        $rel = $cf.FullName.Replace("$RepoRoot\", '')
        $entry = "$rel (未勾选 $uncheckedCount 项)"
        if ($Feature -and ($cf.Name -like "*$Feature*")) {
            $targetChecklists += $entry
        } elseif (-not $Feature) {
            $targetChecklists += $entry
        } else {
            $historicalChecklists += $entry
        }
    }
}

if ($historicalIssues.Count -gt 0 -or $historicalChecklists.Count -gt 0) {
    $histLines = @("其他历史专题尚有未完结的真机待验项（未指定或不属于当前 -Feature '$Feature'）:")
    foreach ($hi in $historicalIssues) { $histLines += "  - 历史工单: $hi" }
    foreach ($hc in $historicalChecklists) { $histLines += "  - 历史清单: $hc" }
    $warnings += ($histLines -join "`n")
}

if ($targetIssues.Count -gt 0 -or $targetChecklists.Count -gt 0) {
    $msgLines = @("存在尚未完成真机验收的项目:")
    foreach ($ni in $targetIssues) { $msgLines += "  - 工单待验: $ni" }
    foreach ($uc in $targetChecklists) { $msgLines += "  - 清单待勾: $uc" }
    $detail = $msgLines -join "`n"
    if ($AllowDraft) {
        $warnings += "$detail`n已启用 -AllowDraft：仅允许发布为 GitHub Draft Release，禁止直接公布正式版。"
    } else {
        $failures += "$detail`n请先完成真机验收并更新工单/清单，或显式传 -AllowDraft 仅发草稿 Release。"
    }
}

foreach ($w in $warnings) {
    Write-Warning $w
}

if ($failures.Count -gt 0) {
    Write-Host "`n== 发布前置门禁未通过 ==" -ForegroundColor Red
    foreach ($f in $failures) {
        Write-Host " - $f" -ForegroundColor Red
    }
    exit 1
}

Write-Host "`n== 发布前置门禁通过 ==" -ForegroundColor Green
exit 0
