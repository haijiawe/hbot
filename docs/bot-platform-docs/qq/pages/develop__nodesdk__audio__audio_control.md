---
source: https://bot.q.qq.com/wiki/develop/nodesdk/audio/audio_control.html
title: 音频控制 v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 音频控制 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/audio/audio_control.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

用于控制音频。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelID | 是 | string | 子频道 ID |
| audioControl | 是 | [AudioControl](#audiocontrol) | audio 控制参数 |

### AudioControl

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| audio\_url | string | 音频数据的 url status 为 0 时传 |
| text | string | 状态文本（比如：简单爱-周杰伦），可选，status 为 0 时传，其他操作不传 |
| status | [STATUS](#status) | 播放状态，参考 STATUS |

### STATUS

| 字段名 | 值 | 描述 |
| --- | --- | --- |
| START | 0 | 开始播放操作 |
| PAUSE | 1 | 暂停播放操作 |
| RESUME | 2 | 继续播放操作 |
| STOP | 3 | 停止播放操作 |

## 返回说明

成功返回空对象。

## 返回示例

`data`：
