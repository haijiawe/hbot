#Requires -Version 7.0
<#
.SYNOPSIS
    E-01 覆盖率基线：只出数字，不设门。

.DESCRIPTION
    Rust 走 `cargo-llvm-cov`，前端走 `vitest --coverage`。两条都写进
    `audit/evidence/`；脚本不自动安装工具，缺了只提示。

.PARAMETER SkipRust
    跳过 Rust 覆盖率（只想重跑前端时用）。

.PARAMETER SkipWeb
    跳过前端覆盖率。
#>
[CmdletBinding()]
param(
    [switch]$SkipRust,
    [switch]$SkipWeb
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$evidence = Join-Path $repo 'audit\evidence'
New-Item -ItemType Directory -Force -Path $evidence | Out-Null

if (-not $SkipRust) {
    if (-not (Get-Command cargo-llvm-cov -ErrorAction SilentlyContinue)) {
        $probe = & cargo llvm-cov --version 2>$null
        if ($LASTEXITCODE -ne 0) {
            Write-Host '缺少 cargo-llvm-cov；先跑 `cargo install cargo-llvm-cov --locked`，本脚本不代装。' -ForegroundColor Yellow
            exit 2
        }
    }
    Write-Host '== Rust 覆盖率 ==' -ForegroundColor Cyan
    # 低并发 + 关调试信息：Windows 上全 workspace 插桩链接很容易把内存/磁盘打满，
    # CI 里同样是这两个环境变量（见 .github/workflows/ci.yml）。
    $env:CARGO_BUILD_JOBS = '2'
    $env:CARGO_PROFILE_DEV_DEBUG = '0'
    $env:CARGO_PROFILE_TEST_DEBUG = '0'
    Push-Location $repo
    try {
        & cargo llvm-cov --workspace --text --summary-only --no-fail-fast 2>&1 |
            Tee-Object -FilePath (Join-Path $evidence 'coverage-rust.txt')
        $rustExit = $LASTEXITCODE
    }
    finally {
        Pop-Location
    }
    Write-Host "Rust 覆盖率退出码：$rustExit（日志 audit/evidence/coverage-rust.txt）"
}
else {
    $rustExit = 0
}

if (-not $SkipWeb) {
    Write-Host '== Web 覆盖率 ==' -ForegroundColor Cyan
    Push-Location (Join-Path $repo 'apps\web')
    try {
        & npm run coverage 2>&1 |
            Tee-Object -FilePath (Join-Path $evidence 'coverage-web.txt')
        $webExit = $LASTEXITCODE
    }
    finally {
        Pop-Location
    }
    Write-Host "Web 覆盖率退出码：$webExit（日志 audit/evidence/coverage-web.txt）"
}
else {
    $webExit = 0
}

if ($rustExit -ne 0 -or $webExit -ne 0) {
    exit 1
}
