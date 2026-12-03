---
source: https://bot.q.qq.com/wiki/develop/nodesdk/message/post_ark_messages.html
title: 发送模板消息 v1.0.0
last_updated: 4/28/2022, 8:32:32 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发送模板消息 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/message/post_ark_messages.html
> 官方“上次更新”：4/28/2022, 8:32:32 PM

注意

-   要求操作人在该子频道具有`发送消息`和 `模板消息` 的权限。
-   调用前需要先申请消息模板，这一步会得到一个模板 id，在请求时填在 `ark.template_id` 上。
-   发送成功之后，会触发一个创建消息的事件。
-   可用模板参考[消息模板](/wiki/develop/nodesdk/message/message_template.html)
-   如果发送的消息中包含链接（网页、图片、视频链接等），**需要提前在[机器人管理端 (opens new window)](https://bot.q.qq.com/#/developer/developer-setting)报备**，操作流程：操作路径为：“开发设置” -> “消息 URL 配置”

## 使用示例

需要关注`ark`字段的使用。

## 参数说明

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| channelID | 是 | string | 子频道 ID |
| messsage | 是 | [MessageToCreate](#messagetocreate) | 消息体结构 |

### MessageToCreate

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| content | string | 消息内容，文本内容，支持[内嵌格式](/wiki/develop/nodesdk/message/message_format.html) |
| embed | [MessageEmbed](#messageembed) | embed 消息，一种特殊的 ark |
| ark | [MessageArk](#messageark) | ark 消息 |
| image | string | 图片 url 地址 |
| msg\_id | string | 要回复的消息 id。**带了 msg\_id 视为被动回复消息，否则视为主动推送消息** |

### MessageEmbed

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

### MessageEmbedField

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| name | string | 字段名 |

### MessageArk

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| template\_id | number | ark 模板 id（需要先申请） |
| kv | [MessageAkrKv\[\]](#messagearkkv) | kv 值列表 |

### MessageArkKv

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| key | string | key |
| value | string | value |
| obj | [MessageArkObj\[\]](#messagearkobj) | ark obj 类型的列表 |

### MessageArkObj

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| obj\_kv | [MessageArkObjKv\[\]](#messageobjkv) | ark objkv 列表 |

### MessageArkObjKv

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| key | string | key |
| value | string | value |

## 参数示例

假设模板如下，其中`#META_LIST#`类型为数组、`#META_URL#`类型为 `URL`、其他为文本。

请求体中的 ark 内容为

则实际下发的 json 为

## 返回说明

返回[Message](#message) 对象。

### Message

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 消息 id |
| channel\_id | string | 子频道 ID |
| guild\_id | string | 频道 ID |
| content | string | 消息内容 |
| timestamp | string | 消息创建时间，是个 `iISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| edited\_timestamp | string | 消息编辑时间，是个 `iISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| mention\_everyone | boolean | 是否是@全员消息 |
| author | [User](#user) | 消息创建者 |
| member | [Member](#member) | 消息创建者的 member 信息 |

### User

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户 ID |
| username | string | 用户名 |
| bot | boolean | 是否是机器人 |

### Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| roles | string\[\] | 用户在频道内的身份组 ID，默认值可参考[DefaultRoleIDs](#defaultroleids) |
| joined\_at | string | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |

### DefaultRoleIDs

系统默认生成下列身份组 ID。

| 身份组 ID 默认值 | 描述 |
| --- | --- |
| 1 | 全体成员 |
| 2 | 管理员 |
| 4 | 群主/创建者 |
| 5 | 子频道管理员 |

## 返回示例
