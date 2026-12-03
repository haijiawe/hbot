---
source: https://bot.q.qq.com/wiki/develop/nodesdk/
title: NodeSDK 接入指南
last_updated: 5/20/2026, 8:38:10 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# NodeSDK 接入指南

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/
> 官方“上次更新”：5/20/2026, 8:38:10 PM

## 介绍

`NodeSDK`主要基于[基础 API](/wiki/develop/api/)封装，提供给用户一种简单、高效的使用方式。

## 安装 [![qq-guild-bot](https://badgen.net/npm/v/qq-guild-bot)](https://www.npmjs.com/package/qq-guild-bot "qq-guild-bot")

注意

`@tencent-connect/bot-node-sdk`已更名为`qq-guild-bot`。 原包已废弃，请使用新包！!

## 使用示例

使用前请先确保已在机器人平台[创建机器人 (opens new window)](https://bot.q.qq.com/wiki/#_4-%E5%88%9B%E5%BB%BA%E6%9C%BA%E5%99%A8%E4%BA%BA)，并拿到相应的`BotAppID`及`BotToken`。

-   intents 可选值举例：`['GUILDS', 'GUILD_MEMBERS', 'GUILD_MESSAGES','GUILD_MESSAGE_REACTIONS','DIRECT_MESSAGE', 'INTERACTION','MESSAGE_AUDIT','FORUMS_EVENT','AUDIO_ACTION', 'PUBLIC_GUILD_MESSAGES']`，[详情参考 (opens new window)](https://bot.q.qq.com/wiki/develop/api/gateway/intents.html)。
-   沙箱配置说明：[接口域名](/wiki/develop/api/#接口域名)

注意

-   事件类型的订阅，是有权限控制的，除了 `GUILDS`，`PUBLIC_GUILD_MESSAGES`，`DIRECT_MESSAGE`，`GUILD_MEMBERS` 事件是基础的事件，默认有权限订阅之外，其他的特殊事件，都需要**经过申请才能够使用**，如果在鉴权的时候传递了无权限的 `intents`，`websocket` **会报错，并直接关闭连接**。
    
-   `intents`传**空数组**时，将默认开启**全部**事件类型的监听。
    

通过上述示例代码我们可以拿到整个 NodeSDK 最核心的两个对象`client`和`ws`，整个 SDK 能力将由这两个对象提供。

### 使用 client

`client`提供了一系列操作频道和发送消息的能力，如：创建频道、创建频道身份组、发送私信等等，具体能力见左侧菜单。

#### client 调用示例

以给子频道发送消息为例，使用示例如下：

### client 返回示例

`client`操作的返回结果与[REST OPENAPI 接口 (opens new window)](https://bot.q.qq.com/wiki/develop/api/#%E6%8E%A5%E5%8F%A3%E8%AF%B4%E6%98%8E)保持一致。

提示

针对返回失败的情况，可查看[错误状态码](/wiki/develop/api/openapi/error/error.html#错误处理)描述。

### 使用 ws

`ws`用于频道内消息监听，**如要使用`client`向指定子频道发送消息，必须先建立 ws 连接**。

#### ws 调用示例

### ws 返回示例

以下是某个监听的返回示例：

拿 **“创建子频道”** 场景举个例子：

上述代码打印信息为：

## SDK 架构说明

整个 SDK 设计与实现基于**两条主线**：

-   **主动的事件触发**
    -   频道操作能力：子频道增删改、身份组增删改、成员增删改等。
    -   主动消息推送能力。
-   **被动的事件监听**
    -   通过 `websocket` 监听事件。

SDK 分三层设计：`应用层`、`框架层`、`基础层`，具体结构如下图所示：

![SDK 底层架构设计](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/framework.771ed2b7.png)
