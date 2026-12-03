---
source: https://bot.q.qq.com/wiki/develop/nodesdk/channel/post_channels.html
title: 创建子频道 v1.0.0
last_updated: 1/20/2022, 10:45:14 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建子频道 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/channel/post_channels.html
> 官方“上次更新”：1/20/2022, 10:45:14 AM

创建一个子频道。

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

## 使用示例

注意

-   要求操作人具有管理频道的权限，如果是机器人，则需要将机器人设置为管理员。
-   创建成功后，返回创建成功的子频道对象，同时会触发一个频道创建的事件通知。
-   目前不支持创建的子频道类型
    -   子频道分组

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |
| channel | 是 | [Channel](#channel) | 子频道对象 |

### Channel

| 字段名 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| name | string | 是 | 子频道名 |
| type | number | 是 | 子频道类型 [ChannelType](#channeltype) |
| sub\_type | number | 是 | 子频道子类型 [ChannelSubType](#channelsubtype) |
| position | number | 否 | 排序，非必填 |
| parent\_id | string | 否 | 分组 ID |
| private\_type | number | 否 | 子频道私密类型 [PrivateType](#privatetype) |
| private\_user\_ids | string\[\] | 否 | 私密子频道成员 ID |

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

### PrivateType

| 值 | 描述 |
| --- | --- |
| 0 | 公开频道 |
| 1 | 群主管理员可见 |
| 2 | 群主管理员 + 指定成员 |

## 返回说明

返回 [ChannelRes](#channelres) 对象。

### ChannelRes

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 子频道 ID |
| guild\_id | string | 频道 ID |
| name | string | 子频道名 |
| type | number | 子频道类型 [ChannelType](#channeltype) |
| sub\_type | number | 子频道子类型 [ChannelSubType](#channelsubtype) |
| position | number | 排序，非必填 |
| owner\_id | string | 创建人用户 ID |

## 返回示例

`data`：
