---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/model/audio.html
title: 语音对象(AudioControl)
last_updated: 12/23/2021, 3:19:13 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 语音对象(AudioControl)

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/model/audio.html
> 官方“上次更新”：12/23/2021, 3:19:13 PM

## AudioControl

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| audio\_url | string | 音频数据的 url status 为 0 时传 |
| text | string | 状态文本（比如：简单爱-周杰伦），可选，status 为 0 时传，其他操作不传 |
| status | [STATUS](#status) | 播放状态，参考 STATUS |

## STATUS

| 字段名 | 值 | 描述 |
| --- | --- | --- |
| START | 0 | 开始播放操作 |
| PAUSE | 1 | 暂停播放操作 |
| RESUME | 2 | 继续播放操作 |
| STOP | 3 | 停止播放操作 |

## AudioAction

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| channel\_id | string | 子频道 ID |
| audio\_url | string | 音频数据的 url status 为 0 时传 |
| text | string | 状态文本（比如：简单爱-周杰伦），可选，status 为 0 时传，其他操作不传 |
