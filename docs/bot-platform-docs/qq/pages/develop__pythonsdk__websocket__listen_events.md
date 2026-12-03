---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/websocket/listen_events.html
title: 事件监听
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 事件监听

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/websocket/listen_events.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

**本文档概述[botpy的事件监听 (opens new window)](https://github.com/tencent-connect/botpy/blob/feature/botpy_1.0/botpy/flags.py)**

## 准备

## 使用方式

通过继承实现`bot.Client`, 实现自己的机器人Client

在`MyClient`类中调用函数实现处理事件的功能

## 监听的事件

### 公域消息事件的监听

首先需要订阅事件`public_guild_messages`

| 对应函数 | 说明 |
| --- | --- |
| on\_at\_message\_create(self, message: Message) | 当收到@机器人的消息时 |
| on\_public\_message\_delete(self, message: Message) | 当频道的消息被删除时 |

-   **注：需要引入`Message`**

### 消息事件的监听

-   **仅 私域 机器人能够设置此 intents**

首先需要订阅事件`guild_messages`

| 对应函数 | 说明 |
| --- | --- |
| on\_message\_create(self, message: Message) | 发送消息事件，代表频道内的全部消息，而不只是 at 机器人的消息。  
内容与 AT\_MESSAGE\_CREATE 相同 |
| on\_message\_delete(self, message: Message) | 删除（撤回）消息事件 |

-   **注：需要引入`Message`**

### 私信事件的监听

首先需要订阅事件`direct_message`

| 对应函数 | 说明 |
| --- | --- |
| on\_direct\_message\_create(self, message: DirectMessage) | 当收到用户发给机器人的私信消息时 |
| on\_direct\_message\_delete(self, message: DirectMessage) | 删除（撤回）消息事件 |

-   **注：需要引入`DirectMessage`**

### 消息相关互动事件的监听

首先需要订阅事件`guild_message_reactions`

| 对应函数 | 说明 |
| --- | --- |
| on\_message\_reaction\_add(self, reaction: Reaction) | 为消息添加表情表态 |
| on\_message\_reaction\_remove(self, reaction: Reaction) | 为消息删除表情表态 |

-   **注：需要引入`Reaction`**

### 频道事件的监听

首先需要订阅事件`guilds`

| 对应函数 | 说明 |
| --- | --- |
| on\_guild\_create(self, guild: Guild) | 当机器人加入新guild时 |
| on\_guild\_update(self, guild: Guild) | 当guild资料发生变更时 |
| on\_guild\_delete(self, guild: Guild) | 当机器人退出guild时 |
| on\_channel\_create(self, channel: Channel) | 当channel被创建时 |
| on\_channel\_update(self, channel: Channel) | 当channel被更新时 |
| on\_channel\_delete(self, channel: Channel) | 当channel被删除时 |

-   **注：需要引入`Guild`和`Channel`**

### 频道成员事件的监听

首先需要订阅事件`guild_members`

| 对应函数 | 说明 |
| --- | --- |
| on\_guild\_member\_add(self, member: Member) | 当成员加入时 |
| on\_guild\_member\_update(self, member: Member) | 当成员资料变更时 |
| on\_guild\_member\_remove(self, member: Member) | 当成员被移除时 |

-   **注：需要引入`GuildMember`**

### 互动事件的监听

首先需要订阅事件`interaction`

| 对应函数 | 说明 |
| --- | --- |
| on\_interaction\_create(self, interaction: Interaction) | 当收到用户发给机器人的私信消息时 |

-   **注：需要引入`Interaction`**

### 消息审核事件的监听

首先需要订阅事件`message_audit`

| 对应函数 | 说明 |
| --- | --- |
| on\_message\_audit\_pass(self, message: MessageAudit) | 消息审核通过 |
| on\_message\_audit\_reject(self, message: MessageAudit) | 消息审核不通过 |

-   **注：需要引入`MessageAudit`**

### 论坛事件的监听

-   **仅 私域 机器人能够设置此 intents**

首先需要订阅事件`forums`

| 对应函数 | 说明 |
| --- | --- |
| on\_forum\_thread\_create(self, thread: Thread) | 当用户创建主题时 |
| on\_forum\_thread\_update(self, thread: Thread) | 当用户更新主题时 |
| on\_forum\_thread\_delete(self, thread: Thread) | 当用户删除主题时 |
| on\_forum\_post\_create(self, post: Post) | 当用户创建帖子时 |
| on\_forum\_post\_delete(self, post: Post) | 当用户删除帖子时 |
| on\_forum\_reply\_create(self, reply: Reply) | 当用户回复评论时 |
| on\_forum\_reply\_delete(self, reply: Reply) | 当用户删除评论时 |
| on\_forum\_publish\_audit\_result(self, auditresult: AuditResult) | 当用户发表审核通过时 |

-   **注：需要引入`Thread`、`Post`、`Reply`和`AuditResult`**

### 音频事件的监听

首先需要订阅事件`audio_action`

| 对应函数 | 说明 |
| --- | --- |
| on\_audio\_start(self, audio: Audio) | 音频开始播放时 |
| on\_audio\_finish(self, audio: Audio) | 音频播放结束时 |
| on\_audio\_on\_mic(self, audio: Audio) | 上麦时 |
| on\_audio\_off\_mic(self, audio: Audio) | 下麦时 |

-   **注：需要引入`Audio`**

## 订阅事件的方法

### 方法一：

在Intents中填入对应的[参数](#%E5%8F%82%E6%95%B0%E5%88%97%E8%A1%A8)

例子：

### 方法二：

然后打开对应的订阅([参数列表](#%E5%8F%82%E6%95%B0%E5%88%97%E8%A1%A8))

-   **说明**

方法二对应的快捷订阅方式为

1.  订阅所有事件

2.  订阅所有的公域事件

#### 参数列表

| 参数 | 含义 |
| --- | --- |
| public\_guild\_messages | 公域消息事件 |
| guild\_messages | 消息事件 **(仅 `私域` 机器人能够设置此 intents)** |
| direct\_message | 私信事件 |
| guild\_message\_reactions | 消息相关互动事件 |
| guilds | 频道事件 |
| guild\_members | 频道成员事件 |
| interaction | 互动事件 |
| message\_audit | 消息审核事件 |
| forums | 论坛事件 **(仅 `私域` 机器人能够设置此 intents)** |
| audio\_action | 音频事件 |
