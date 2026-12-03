---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/channel/get_channel.html
title: 获取子频道信息
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取子频道信息

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/channel/get_channel.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

获取子频道 channel 详情

## 使用示例

## 参数说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | String | 子频道 ID |

## 返回说明

字段参见 [Channel](#Channel)

# 子频道对象(Channel)

子频道对象中所涉及的 ID 类数据，都仅在机器人场景流通，与真实的 ID 无关。请不要理解为真实的 ID

### Channel

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | String | 子频道id |
| guild\_id | String | 频道id |
| name | String | 子频道名 |
| type | int | 子频道类型 [ChannelType](#channeltype) |
| sub\_type | int | 子频道子类型 [ChannelSubType](#channelsubtype) |
| position | int | 排序，必填，而且不能够和其他子频道的值重复 |
| parent\_id | String | 分组 id |
| owner\_id | String | 创建人 id |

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

注：由于 QQ 频道还在持续的迭代中，经常会有新的子频道类型增加，文档更新不一定及时，开发者识别 `ChannelType` 时，请注意相关的未知类型的处理。

### ChannelSubType

| 值 | 描述 |
| --- | --- |
| 0 | 闲聊 |
| 1 | 公告 |
| 2 | 攻略 |
| 3 | 开黑 |

## 返回示例

`data`：
