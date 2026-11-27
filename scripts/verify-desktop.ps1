#Requires -Version 7.0
<#
.SYNOPSIS
    桌面验证总入口：一次跑完 autostart / crash-report / single-instance（可选托盘两条）。

.DESCRIPTION
    五个 `verify-*.ps1` 原来各跑各的，CI 和 PR 都不知道该跑哪些。这里提供统一入口：

    - 默认跑三条**无头可跑**的：开机自启、崩溃报告、单实例。单实例默认加
      `-SkipForegroundCheck`，因为 CI/远程会话拿不到前台窗口，窗口恢复那一步会假红；
      真机要硬验前台时加 `-StrictForeground`。
    - `-IncludeTray` 再跑 `verify-tray-actions.ps1` 和 `verify-tray-close.ps1`；这两条
      必须有可见桌面会话，CI runner 不跑。
    - 每条输出单独落日志；失败不早停，最后汇总退出码。

.PARAMETER ExePath
    桌面主 exe。默认 `target/debug/hbot-desktop.exe`。

.PARAMETER IncludeTray
    追加托盘动作与托盘关闭两条；需要真实可见的桌面会话。

.PARAMETER Headless
    无头档：autostart / crash-report / single-instance 三条，单实例加 `-SkipWindowCheck`；
    不跑托盘。CI runner 与远程会话用这一档。

.PARAMETER StrictForeground
    单实例脚本把“主窗口成为前台窗口”当硬断言；默认只报 WARN。

.EXAMPLE
    pwsh -File scripts/verify-desktop.ps1

.EXAMPLE
    pwsh -File scripts/verify-desktop.ps1 -Headless

.EXAMPLE
    pwsh -File scripts/verify-desktop.ps1 -IncludeTray
#>
[CmdletBinding()]
param(
    [string]$ExePath = '',
    [switch]$IncludeTray,
    [switch]$Headless,
    [switch]$StrictForeground
)

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $PSScriptRoot '..\target\debug\hbot-desktop.exe'
}
$ExePath = (Resolve-Path -LiteralPath $ExePath).Path

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logRoot = Join-Path $env:TEMP "hbot-verify-desktop-$stamp"
New-Item -ItemType Directory -Path $logRoot -Force | Out-Null

$suites = @(
    @{ Name = 'autostart'; Script = 'verify-autostart.ps1'; Args = @() }
    @{ Name = 'crash-report'; Script = 'verify-crash-report.ps1'; Args = @() }
    @{
        Name = 'single-instance'
        Script = 'verify-single-instance.ps1'
        Args = if ($Headless) { @('-SkipWindowCheck') } elseif ($StrictForeground) { @('-StrictForeground') } else { @('-SkipForegroundCheck') }
    }
)
if ($IncludeTray -and -not $Headless) {
    $suites += @{ Name = 'tray-actions'; Script = 'verify-tray-actions.ps1'; Args = @() }
    $suites += @{ Name = 'tray-close'; Script = 'verify-tray-close.ps1'; Args = @() }
}

Write-Host "桌面验证：$ExePath" -ForegroundColor Cyan
Write-Host "日志目录：$logRoot"
Write-Host "套件：$($suites.Name -join ' / ')"
if ($Headless) {
    Write-Host '无头档：单实例跳过可见窗口检查，托盘两条不跑。' -ForegroundColor Yellow
    if ($IncludeTray) {
        Write-Host '-Headless 与 -IncludeTray 同时给出，按无头档执行。' -ForegroundColor Yellow
    }
}
elseif (-not $IncludeTray) {
    Write-Host '托盘两条未跑（需要可见桌面会话）；要跑加 -IncludeTray。' -ForegroundColor Yellow
}

$results = @()
foreach ($suite in $suites) {
    $scriptPath = Join-Path $PSScriptRoot $suite.Script
    if (-not (Test-Path -LiteralPath $scriptPath)) {
        $results += [pscustomobject]@{ Suite = $suite.Name; ExitCode = 127; Log = ''; Error = '脚本不存在' }
        continue
    }
    $log = Join-Path $logRoot ($suite.Name + '.log')
    Write-Host ''
    Write-Host "== $($suite.Name) ==" -ForegroundColor Cyan
    & pwsh -NoProfile -File $scriptPath -ExePath $ExePath @($suite.Args) 2>&1 |
        Tee-Object -FilePath $log
    $exitCode = $LASTEXITCODE
    $results += [pscustomobject]@{ Suite = $suite.Name; ExitCode = $exitCode; Log = $log; Error = '' }
    if ($exitCode -ne 0) {
        Write-Host "[FAIL] $($suite.Name) 退出码 $exitCode（日志：$log）" -ForegroundColor Red
    }
    else {
        Write-Host "[PASS] $($suite.Name)" -ForegroundColor Green
    }
}

Write-Host ''
Write-Host '== 汇总 ==' -ForegroundColor Cyan
$results | ForEach-Object {
    $status = if ($_.ExitCode -eq 0) { 'PASS' } else { "FAIL($($_.ExitCode))" }
    Write-Host ("  {0,-18} {1,-8} {2}" -f $_.Suite, $status, $_.Log)
}
$failed = @($results | Where-Object { $_.ExitCode -ne 0 })
Write-Host "日志留在：$logRoot"
if ($failed.Count -gt 0) {
    Write-Host "失败 $($failed.Count) 条：$($failed.Suite -join ', ')" -ForegroundColor Red
    exit 1
}
Write-Host '全部通过。' -ForegroundColor Green
exit 0
