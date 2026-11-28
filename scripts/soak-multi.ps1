<#
.SYNOPSIS
C-04 多 Bot soak：1 个项目、5 个 Bot、每个 3 个会话，真实 SQLite + 真实 supervisor 队列。

.DESCRIPTION
`crates/hbot-bot/examples/soak_multi.rs` 起 5 个 `Supervisor`，每个声明 3 个会话，
按 `interval-ms` 并发注入；入队、去重、每会话串行、handler、mark_processed 全部走
生产路径，库是真的。本脚本负责进程级采样与判据，不把“脚本自己串行”当成并发。

判据（与 docs/spikes/S16-multi-bot-soak.md 对齐）：
  1. p95 注入→完成 < 2000 ms，max < 10000 ms；
  2. eventsDropped = 0（队列满/重复/handler 失败都算 dropped）；
  3. completed = sent（收尾 30 秒内排空）；
  4. Private 内存斜率 < 10 MB / 10 min，峰值 < 首采 + 250 MB；
  5. 实际运行时长不少于计划时长的 95%（防止参数写错跑成 3 秒就绿）。

.EXAMPLE
  pwsh -File scripts/soak-multi.ps1 -Minutes 10
  pwsh -File scripts/soak-multi.ps1 -Minutes 2 -IntervalMs 100 -Tag quick
#>
[CmdletBinding()]
param(
    [double]$Minutes = 10,
    [int]$IntervalMs = 250,
    [int]$Bots = 5,
    [int]$Sessions = 3,
    [string]$Tag = "",
    [int]$SampleSec = 5
)

$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not $Tag) { $Tag = "s16-" + (Get-Date -Format "yyyyMMdd-HHmmss") }
$outDir = Join-Path $repo "_recovery/$Tag"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$outDir = [System.IO.Path]::GetFullPath($outDir)
$reportJson = Join-Path $outDir "soak-multi-report.json"
$samplesCsv = Join-Path $outDir "samples.csv"
$stdout = Join-Path $outDir "soak.out.log"
$stderr = Join-Path $outDir "soak.err.log"

Write-Host "[soak] repo=$repo"
Write-Host "[soak] bots=$Bots sessions=$Sessions minutes=$Minutes interval=${IntervalMs}ms"
Write-Host "[soak] out=$outDir"

& cargo build --release -p hbot-bot --example soak_multi
if ($LASTEXITCODE -ne 0) {
    Write-Host "[soak] release 构建失败，见上方输出" -ForegroundColor Red
    exit 2
}
$bin = Join-Path $repo "target/release/examples/soak_multi.exe"
if (-not (Test-Path $bin)) { $bin = Join-Path $repo "target/release/examples/soak_multi" }
if (-not (Test-Path $bin)) {
    Write-Host "[soak] 找不到 soak_multi 可执行文件" -ForegroundColor Red
    exit 2
}

$args = @(
    "--bots", "$Bots",
    "--sessions", "$Sessions",
    "--minutes", "$Minutes",
    "--interval-ms", "$IntervalMs",
    "--out", $reportJson
)
$process = Start-Process -FilePath $bin -ArgumentList $args -PassThru -WindowStyle Hidden `
    -RedirectStandardOutput $stdout -RedirectStandardError $stderr

"at,elapsedMin,privateMb,workingSetMb" | Out-File -FilePath $samplesCsv -Encoding utf8
$started = Get-Date
$firstMb = $null
$peakMb = $null
$sampleCount = 0

while (-not $process.HasExited) {
    $now = Get-Date
    $elapsed = ($now - $started).TotalMinutes
    $live = Get-Process -Id $process.Id -ErrorAction SilentlyContinue
    if ($live) {
        $privateMb = [math]::Round($live.PrivateMemorySize64 / 1MB, 1)
        $workingMb = [math]::Round($live.WorkingSet64 / 1MB, 1)
        if ($null -eq $firstMb) { $firstMb = $privateMb }
        if ($null -eq $peakMb -or $privateMb -gt $peakMb) { $peakMb = $privateMb }
        $sampleCount += 1
        $row = "{0:o},{1:N3},{2},{3}" -f $now, $elapsed, $privateMb, $workingMb
        $row | Out-File -FilePath $samplesCsv -Append -Encoding utf8
        Write-Host ("[soak] {0,6:N2} min  private {1,7} MB  working {2,7} MB" -f $elapsed, $privateMb, $workingMb)
    }
    $process.WaitForExit($SampleSec * 1000) | Out-Null
}

$exitCode = $process.ExitCode
$durationMin = ((Get-Date) - $started).TotalMinutes
Write-Host "[soak] 进程退出码 $exitCode，实际 $([math]::Round($durationMin,2)) min"

if (-not (Test-Path $reportJson)) {
    Write-Host "[soak] 没有生成报告：$reportJson（先看 $stderr）" -ForegroundColor Red
    exit 3
}
$summary = Get-Content $reportJson -Raw | ConvertFrom-Json

$rows = @(Get-Content $samplesCsv | Select-Object -Skip 1 | ForEach-Object {
    $parts = $_ -split ","
    if ($parts.Count -ge 3 -and $parts[1] -ne "" -and $parts[2] -ne "") {
        [pscustomobject]@{ x = [double]$parts[1]; y = [double]$parts[2] }
    }
})
$slopeMbPer10Min = 0.0
if ($rows.Count -ge 3) {
    $meanX = ($rows | Measure-Object -Property x -Average).Average
    $meanY = ($rows | Measure-Object -Property y -Average).Average
    $num = 0.0
    $den = 0.0
    foreach ($row in $rows) {
        $num += ($row.x - $meanX) * ($row.y - $meanY)
        $den += ($row.x - $meanX) * ($row.x - $meanX)
    }
    if ($den -gt 0) { $slopeMbPer10Min = [math]::Round($num / $den * 10, 2) }
}

$checks = @()
$checks += [pscustomobject]@{
    name = "latency-p95"
    pass = ($null -ne $summary.p95Ms -and $summary.p95Ms -lt 2000)
    detail = "p95 $($summary.p95Ms) ms / max $($summary.maxMs) ms / p50 $($summary.p50Ms) ms"
}
$checks += [pscustomobject]@{
    name = "latency-max"
    pass = ($null -ne $summary.maxMs -and $summary.maxMs -lt 10000)
    detail = "max $($summary.maxMs) ms"
}
$checks += [pscustomobject]@{
    name = "events-dropped"
    pass = ([int]$summary.eventsDropped -eq 0)
    detail = "dropped $($summary.eventsDropped) / sent $($summary.eventsSent)"
}
$checks += [pscustomobject]@{
    name = "events-drained"
    pass = ([int]$summary.eventsCompleted -eq [int]$summary.eventsSent)
    detail = "completed $($summary.eventsCompleted) / sent $($summary.eventsSent)"
}
$checks += [pscustomobject]@{
    name = "memory-slope"
    pass = ($slopeMbPer10Min -lt 10)
    detail = "$slopeMbPer10Min MB / 10 min"
}
$checks += [pscustomobject]@{
    name = "memory-peak"
    pass = ($null -ne $firstMb -and $null -ne $peakMb -and ($peakMb - $firstMb) -lt 250)
    detail = "first $firstMb MB, peak $peakMb MB"
}
$checks += [pscustomobject]@{
    name = "duration"
    pass = ($durationMin -ge ($Minutes * 0.95))
    detail = "$([math]::Round($durationMin,2)) min / planned $Minutes min"
}

$report = [pscustomobject]@{
    tag = $Tag
    startedAt = $started.ToString("o")
    bots = $Bots
    sessionsPerBot = $Sessions
    plannedMinutes = $Minutes
    actualMinutes = [math]::Round($durationMin, 2)
    intervalMs = $IntervalMs
    samples = $sampleCount
    memoryFirstMb = $firstMb
    memoryPeakMb = $peakMb
    memorySlopeMbPer10Min = $slopeMbPer10Min
    summary = $summary
    checks = $checks
    failed = @($checks | Where-Object { -not $_.pass }).Count
}
$reportPath = Join-Path $outDir "soak-judgement.json"
$report | ConvertTo-Json -Depth 8 | Out-File -FilePath $reportPath -Encoding utf8

Write-Host ""
Write-Host "===== C-04 多 Bot soak 判据 ====="
foreach ($check in $checks) {
    $mark = if ($check.pass) { "PASS" } else { "FAIL" }
    Write-Host ("[{0}] {1,-18} {2}" -f $mark, $check.name, $check.detail)
}
Write-Host ""
Write-Host "[soak] 报告 $reportPath"
if ($report.failed -gt 0) { Write-Host "[soak] $($report.failed) 条判据未过" -ForegroundColor Red; exit 1 }
Write-Host "[soak] 全部通过" -ForegroundColor Green
exit 0
