---
source: https://bot.q.qq.com/wiki/develop/nodesdk/channel/get_channels.html
title: 获取子频道列表 v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取子频道列表 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/channel/get_channels.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

获取子频道列表，子频道用[Channel](/wiki/develop/nodesdk/model/channel.html)描述。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |

## 返回说明

返回 [Channel](#channel) 数组。

### Channel

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 子频道 ID |
| guild\_id | string | 频道 ID |
| name | string | 子频道名 |
| type | number | 子频道类型 [ChannelType](#channeltype) |
| sub\_type | number | 子频道子类型 [ChannelSubType](#channelsubtype) |
| position | number | 排序，非必填 |
| parent\_id | string | 分组 ID |
| owner\_id | string | 创建人 ID |

### ChannelType

| 值 | 描述 |
| --- | --- |
| 0 | 文字子频道 |
| 1 | 保留，不可用 |
| 2 | 语音子频道 |
| 3 | 保留，不可用 |
| 4 | 子频道分组 |
| 10005 | 直播子频道 |
| 10006 | 应用子频道 |
| 10007 | 论坛子频道 |

注：由于 QQ 频道还在持续的迭代中，经常会有新的子频道类型增加，文档更新不一定及时，开发者识别 `ChannelType` 时，请注意相关的未知 ID 的处理。

### ChannelSubType

| 值 | 描述 |
| --- | --- |
| 0 | 闲聊 |
| 1 | 公告 |
| 2 | 攻略 |
| 3 | 开黑 |

## 返回示例

`data`：
