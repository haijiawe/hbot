---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/audio/post_audio.html
title: 音频控制
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 音频控制

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/audio/post_audio.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

## 使用示例

## 参数说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channelId | string | 子频道 id |
| AudioControl | [AudioControl](#AudioControl) | audio 控制参数 |

## 返回说明

字段参见 [AudioControl](#AudioControl)

# 语音对象

## AudioControl

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| URL | string | 音频数据的 url status 为 0 时传 |
| Text | string | 状态文本（比如：简单爱-周杰伦），可选，status 为 0 时传，其他操作不传 |
| Status | STATUS | 播放状态，参考 [AudioStatus](#AudioStatus) |

### AudioStatus

| 字段名 | 值 | 描述 |
| --- | --- | --- |
| START | 0 | 开始播放操作 |
| PAUSE | 1 | 暂停播放操作 |
| RESUME | 2 | 继续播放操作 |
| STOP | 3 | 停止播放操作 |
