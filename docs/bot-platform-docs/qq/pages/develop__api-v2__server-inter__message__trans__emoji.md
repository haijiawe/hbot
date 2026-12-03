---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/message/trans/emoji.html
title: 表情表态
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 表情表态

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/message/trans/emoji.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

说明

目前表情表态仅支持在频道内使用

## 机器人发表表情表态

### 接口

### 功能描述

对消息 `message_id` 进行表情表态

### 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | 子频道ID |
| message\_id | string | 消息ID |
| type | int | 表情类型，参考 [EmojiType](/wiki/develop/api-v2/openapi/emoji/model.html#EmojiType) |
| id | string | 表情ID，参考 [Emoji 列表](</wiki/develop/api-v2/openapi/emoji/model.html#Emoji 列表>) |

### 返回

成功返回 HTTP 状态码 `204`。

### 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

### 示例

请求数据包

## 删除机器人发表的表情表态

### 接口

### 功能描述

删除自己对消息 `message_id` 的表情表态

### 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | 子频道ID |
| message\_id | string | 消息ID |
| type | int | 表情类型，参考 [EmojiType](/wiki/develop/api-v2/openapi/emoji/model.html#EmojiType) |
| id | string | 表情ID，参考 [Emoji 列表](</wiki/develop/api-v2/openapi/emoji/model.html#Emoji 列表>) |

### 返回

成功返回 HTTP 状态码 `204`。

### 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

### 示例

请求数据包

## 获取消息表情表态的用户列表

### 接口

### 功能描述

拉取对消息 `message_id` 指定表情表态的用户列表

### Path 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | 子频道ID |
| message\_id | string | 消息ID |
| type | int | 表情类型，参考 EmojiType |
| id | string | 表情ID，参考 Emoji 列表 |

### Query 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| cookie | string | 上次请求返回的cookie，第一次请求无需填写 |
| limit | int | 每次拉取数量，默认20，最多50，只在第一次请求时设置 |

### 返回

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| users | array | 用户对象，参考 User，会返回 id, username, avatar |
| cookie | string | 分页参数，用于拉取下一页 |
| is\_end | bool | 是否已拉取完成到最后一页，true代表完成 |

### 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

### 示例

请求数据包

返回数据包

## 事件

### 用户发表

-   **基本概况**

用户对消息进行表情表态时，触发事件通知。

#### MESSAGE\_REACTION\_ADD (intents GUILD\_MESSAGE\_REACTIONS)

##### 发送时机

-   用户对消息进行表情表态时

#### MESSAGE\_REACTION\_REMOVE (intents GUILD\_MESSAGE\_REACTIONS)

##### 发送时机

-   用户对消息进行取消表情表态时

##### 内容

内容为 [MessageReaction](/wiki/develop/api-v2/openapi/reaction/model.html#MessageReaction) 对象

##### 示例
