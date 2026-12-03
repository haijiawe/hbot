param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('telegram', 'onebot11')]
    [string]$Platform
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = 'C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\bot-platform-development\references'
$outDir = Join-Path $root "$Platform-docs"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

function Get-Title([string]$md, [string]$fallback) {
    $line = ($md -split "`r?`n" | Where-Object { $_ -match '^#\s+' } | Select-Object -First 1)
    if ($line) { return ($line -replace '^#\s+', '').Trim() }
    return $fallback
}

function Save-Doc([string]$Title, [string]$Url, [string]$Local) {
    $lastError = $null
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        try {
            $r = Invoke-WebRequest -Uri $Url -UseBasicParsing -TimeoutSec 90
            $md = $r.Content
            $realTitle = Get-Title $md $Title
            $escapedTitle = $realTitle.Replace('\', '\\').Replace('"', '\"')
            $body = "---`nsource: $Url`ntitle: `"$escapedTitle`"`n---`n`n$($md.Trim())`n"
            Set-Content -LiteralPath (Join-Path $outDir $Local) -Value $body -Encoding utf8
            return [pscustomobject]@{ title = $realTitle; url = $Url; local = $Local; status = 'ok'; bytes = $r.RawContentLength }
        }
        catch {
            $lastError = $_.Exception.Message
            if ($Url -match '^https://raw\.githubusercontent\.com/([^/]+)/([^/]+)/master/(.+)$') {
                try {
                    $alt = "https://cdn.jsdelivr.net/gh/$($Matches[1])/$($Matches[2])@master/$($Matches[3])"
                    $r = Invoke-WebRequest -Uri $alt -UseBasicParsing -TimeoutSec 90
                    $md = $r.Content
                    $realTitle = Get-Title $md $Title
                    $escapedTitle = $realTitle.Replace('\', '\\').Replace('"', '\"')
                    $body = "---`nsource: $Url`ntitle: `"$escapedTitle`"`n---`n`n$($md.Trim())`n"
                    Set-Content -LiteralPath (Join-Path $outDir $Local) -Value $body -Encoding utf8
                    return [pscustomobject]@{ title = $realTitle; url = $Url; local = $Local; status = 'ok'; bytes = $r.RawContentLength }
                }
                catch { $lastError = $_.Exception.Message }
            }
            Start-Sleep -Seconds (2 * $attempt)
        }
    }
    return [pscustomobject]@{ title = $Title; url = $Url; local = $null; status = 'error'; error = $lastError }
}

$pages = if ($Platform -eq 'telegram') {
    @(
        @{ Title = 'Bot API 总览'; Url = 'https://core.telegram.org/bots/api.md'; Local = 'bot-api.md' },
        @{ Title = 'Bot API 类型'; Url = 'https://core.telegram.org/bots/api/types.md'; Local = 'bot-api-types.md' },
        @{ Title = 'Bot 介绍'; Url = 'https://core.telegram.org/bots.md'; Local = 'bots.md' },
        @{ Title = 'Bot FAQ'; Url = 'https://core.telegram.org/bots/faq.md'; Local = 'bot-faq.md' }
    )
}
else {
    $base = 'https://raw.githubusercontent.com/botuniverse/onebot-11/master/'
    @(
        @{ Title = '介绍'; Url = $base + 'README.md'; Local = 'README.md' },
        @{ Title = '通信概述'; Url = $base + 'communication/README.md'; Local = 'communication__README.md' },
        @{ Title = 'HTTP'; Url = $base + 'communication/http.md'; Local = 'communication__http.md' },
        @{ Title = 'HTTP POST'; Url = $base + 'communication/http-post.md'; Local = 'communication__http-post.md' },
        @{ Title = '正向 WebSocket'; Url = $base + 'communication/ws.md'; Local = 'communication__ws.md' },
        @{ Title = '反向 WebSocket'; Url = $base + 'communication/ws-reverse.md'; Local = 'communication__ws-reverse.md' },
        @{ Title = '鉴权'; Url = $base + 'communication/authorization.md'; Local = 'communication__authorization.md' },
        @{ Title = '消息概述'; Url = $base + 'message/README.md'; Local = 'message__README.md' },
        @{ Title = '字符串格式'; Url = $base + 'message/string.md'; Local = 'message__string.md' },
        @{ Title = '数组格式'; Url = $base + 'message/array.md'; Local = 'message__array.md' },
        @{ Title = '消息段类型'; Url = $base + 'message/segment.md'; Local = 'message__segment.md' },
        @{ Title = 'API 概述'; Url = $base + 'api/README.md'; Local = 'api__README.md' },
        @{ Title = '公开 API'; Url = $base + 'api/public.md'; Local = 'api__public.md' },
        @{ Title = '隐藏 API'; Url = $base + 'api/hidden.md'; Local = 'api__hidden.md' },
        @{ Title = '事件概述'; Url = $base + 'event/README.md'; Local = 'event__README.md' },
        @{ Title = '消息事件'; Url = $base + 'event/message.md'; Local = 'event__message.md' },
        @{ Title = '通知事件'; Url = $base + 'event/notice.md'; Local = 'event__notice.md' },
        @{ Title = '请求事件'; Url = $base + 'event/request.md'; Local = 'event__request.md' },
        @{ Title = '元事件'; Url = $base + 'event/meta.md'; Local = 'event__meta.md' }
    )
}

$manifest = foreach ($p in $pages) {
    Save-Doc -Title $p.Title -Url $p.Url -Local $p.Local
    Start-Sleep -Milliseconds 150
}

$manifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $outDir 'manifest.json') -Encoding utf8

$ok = @($manifest | Where-Object status -eq 'ok')
$lines = @(
    "# $(if ($Platform -eq 'telegram') { 'Telegram Bot API' } else { 'OneBot 11' }) 官方文档快照",
    '',
    "- 抓取时间：$(Get-Date -Format 'yyyy-MM-ddTHH:mm:ssK')",
    "- 页面：$($ok.Count) / $(@($manifest).Count)",
    '- 正文来自官方站点/官方仓库；本地只做格式转换和索引，不改写事实。',
    '- 先看本索引，再按需读单页；不要把整棵目录一次读进上下文。',
    '',
    '| 标题 | 本地文件 | 官方原文 |',
    '|---|---|---|'
)
foreach ($e in $ok) {
    $lines += "| $($e.title -replace '\|', '\|') | ``$($e.local)`` | $($e.url) |"
}
Set-Content -LiteralPath (Join-Path $outDir 'INDEX.md') -Value ($lines -join "`n") -Encoding utf8

[pscustomobject]@{
    platform = $Platform
    outDir = $outDir
    total = @($manifest).Count
    ok = $ok.Count
    error = @($manifest).Count - $ok.Count
    bytes = (Get-ChildItem -LiteralPath $outDir -Recurse -File | Measure-Object Length -Sum).Sum
} | ConvertTo-Json -Depth 4
