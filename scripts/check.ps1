# Windows 本机检查兜底入口：优先调用 Git Bash 运行唯一的 scripts/check.sh，
# 避免 Windows 下 `bash` 默认命中未安装发行版的 WSL；找不到 Git Bash 时再按同等口
# 径在 PowerShell 顺序执行。
$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$gitCmd = Get-Command git -ErrorAction SilentlyContinue
$gitRoot = if ($gitCmd) { Split-Path -Parent (Split-Path -Parent $gitCmd.Source) } else { $null }
$bashCandidates = @(
    $(if ($gitRoot) { Join-Path $gitRoot 'bin\bash.exe' }),
    $(if ($gitRoot) { Join-Path $gitRoot 'usr\bin\bash.exe' }),
    'D:\utils\Git\bin\bash.exe',
    (Join-Path $env:ProgramFiles 'Git\bin\bash.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Git\bin\bash.exe')
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -Unique

if ($bashCandidates.Count -gt 0) {
    $bashExe = $bashCandidates[0]
    & $bashExe 'scripts/check.sh'
    exit $LASTEXITCODE
}

$env:CARGO_INCREMENTAL = '0'

Write-Host '== cargo fmt --check =='
& cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host '== cargo clippy -D warnings =='
& cargo clippy --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host '== cargo test --all-targets =='
& cargo test --all-targets
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host '== repo hygiene =='
$pyCmd = Get-Command python -ErrorAction SilentlyContinue
if (-not $pyCmd) { $pyCmd = Get-Command python3 -ErrorAction SilentlyContinue }
if (-not $pyCmd) { throw '缺少 python/python3，无法运行 scripts/check-repo-hygiene.py' }
& $pyCmd.Source 'scripts/check-repo-hygiene.py'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host '全部检查通过'
