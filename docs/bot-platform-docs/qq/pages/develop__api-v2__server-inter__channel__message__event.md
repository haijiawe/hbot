---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/message/event.html
title: 频道消息事件
last_updated: 7/21/2026, 3:25:45 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 频道消息事件

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/message/event.html
> 官方“上次更新”：7/21/2026, 3:25:45 AM

## AT\_MESSAGE\_CREATE（intents PUBLIC\_GUILD\_MESSAGES）

### 发送时机

-   用户发送消息，@当前机器人或回复机器人消息时
-   为保障消息投递的速度，消息顺序我们虽然会尽量有序，但是并不保证是严格有序的，如开发者对消息顺序有严格有序的需求，可以自行缓冲消息事件之后，基于 Message.seq 进行排序

### 内容

内容为 [Message](/wiki/develop/api-v2/server-inter/message/template/model.html#message) 对象

### 示例

## MESSAGE\_CREATE（intents PUBLIC\_GUILD\_MESSAGES，私域）

### 发送时机

-   用户在文字子频道内发送的所有聊天消息（私域）
-   为保障消息投递的速度，消息顺序我们虽然会尽量有序，但是并不保证是严格有序的，如开发者对消息顺序有严格有序的需求，可以自行缓冲消息事件之后，基于 Message.seq 进行排序

### 内容

内容为 [Message](/wiki/develop/api-v2/server-inter/message/template/model.html#message) 对象

### 示例

## DIRECT\_MESSAGE\_CREATE（intents DIRECT\_MESSAGE）

### 发送时机

-   用户通过私信发消息给机器人时
-   由于私信场景无法设置沙箱频道，目前私信事件不支持沙箱环境，开发者可以通过用户 id 白名单的方式来调试私信

### 内容

内容为 [Message](/wiki/develop/api-v2/server-inter/message/template/model.html#message) 对象

### 示例

## 消息审核事件

### MESSAGE\_AUDIT\_PASS（intents MESSAGE\_AUDIT）

#### 发送时机

-   消息审核通过

#### 内容

[MessageAudited](/wiki/develop/api-v2/server-inter/message/template/model.html#messageaudited)

### MESSAGE\_AUDIT\_REJECT（intents MESSAGE\_AUDIT）

#### 发送时机

-   消息审核不通过

#### 内容

[MessageAudited](/wiki/develop/api-v2/server-inter/message/template/model.html#messageaudited)

#### 示例
