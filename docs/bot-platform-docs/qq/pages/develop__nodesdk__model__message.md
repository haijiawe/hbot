---
source: https://bot.q.qq.com/wiki/develop/nodesdk/model/message.html
title: 消息对象(Message) v1.0.0
last_updated: 3/4/2022, 6:17:25 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 消息对象(Message) v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/model/message.html
> 官方“上次更新”：3/4/2022, 6:17:25 PM

## Message

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 消息 id |
| channel\_id | string | 子频道 ID |
| guild\_id | string | 频道 ID |
| content | string | 消息内容 |
| timestamp | string | 消息创建时间，是个 `iISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| edited\_timestamp | string | 消息编辑时间，是个 `iISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| mention\_everyone | boolean | 是否是@全员消息 |
| author | [User](../model/user#user) | 消息创建者 |
| attachments | [MessageAttachment\[\]](#messageattachment) | 附件 |
| embeds | [MessageEmbed\[\]](#messageembed) | embed |
| mentions | [User](../model/user#user) | 消息中@的人 |
| member | [Member](/wiki/develop/nodesdk/model/member.html#member) | 消息创建者的 member 信息 |
| ark | [MessageArk](#messageark) | ark 消息 |
| seq | number | 用于消息间的排序，seq 在同一子频道中按从先到后的顺序递增，不同的子频道之前消息无法排序。(目前只在消息事件中有值，后续废弃) |
| seq\_in\_channel | string | 子频道消息 seq，用于消息间的排序，seq 在同一子频道中按从先到后的顺序递增，不同的子频道之前消息无法排序 |
| message\_reference | [MessageReference](#messagereference) 对象 | 引用消息对象 |

## MessageToCreate

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| content | string | 消息内容，文本内容，支持[内嵌格式](/wiki/develop/nodesdk/model/message_format.html) |
| embed | [MessageEmbed](#messageembed) | embed 消息，一种特殊的 ark |
| ark | [MessageArk](#messageark) | ark 消息 |
| image | string | 图片 url 地址 |
| msg\_id | string | 要回复的消息 id。**带了 msg\_id 视为被动回复消息，否则视为主动推送消息** |

## MessageEmbed

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| title | string | 标题 |
| prompt | string | 消息弹窗内容 |
| thumbnail | [MessageEmbedThumbnail](#messageembedthumbnail) | 缩略图 |
| fields | [MessageEmbedField\[\]](#messageembedfield) | embed 字段数据 |

## MessageEmbedThumbnail

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| url | string | 图片地址 |

## MessageEmbedField

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| name | string | 字段名 |

## MessageAttachment

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| url | string | 下载地址 |

## MessageArk

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| template\_id | number | ark 模板 id（需要先申请） |
| kv | [MessageAkrKv\[\]](#messagearkkv) | kv 值列表 |

## MessageArkKv

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| key | string | key |
| value | string | value |
| obj | [MessageArkObj\[\]](#messagearkobj) | ark obj 类型的列表 |

## MessageArkObj

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| obj\_kv | [MessageArkObjKv\[\]](#messageobjkv) | ark objkv 列表 |

## MessageArkObjKv

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| key | string | key |
| value | string | value |

## MessageReference

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| message\_id | string | 需要引用回复的消息 ID |
| ignore\_get\_message\_error | boolean | 是否忽略获取引用消息详情错误，默认否 |

## MessageAudited

消息审核对象

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| audit\_id | string | 消息审核 ID |
| message\_id | string | 消息 ID，只有审核通过事件才会有值 |
| guild\_id | string | 频道 ID |
| channel\_id | string | 子频道 ID |
| audit\_time | string | 消息审核时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| create\_time | string timestamp | 消息创建时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| seq\_in\_channel | string | 子频道消息 seq，用于消息间的排序，seq 在同一子频道中按从先到后的顺序递增，不同的子频道之前消息无法排序 |
