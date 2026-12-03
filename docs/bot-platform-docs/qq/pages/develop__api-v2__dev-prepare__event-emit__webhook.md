---
source: https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/event-emit/webhook.html
title: Webhook 方式
last_updated: 9/11/2026, 7:11:03 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# Webhook 方式

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/event-emit/webhook.html
> 官方“上次更新”：9/11/2026, 7:11:03 PM

QQ 机器人开放平台支持通过使用 HTTP 接口接收事件。开发者可通过[管理端 (opens new window)](https://q.qq.com/qqbot/#/developer/webhook-setting)设定回调地址，监听事件等。

目前回调地址允许配置的端口号为：80、443、8080、8443。

## 签名校验

机器人服务端需要对回调请求进行签名验证以保证数据没有被篡改过。[签名算法](/wiki/develop/api-v2/dev-prepare/interface-framework/sign.html)

## 回调地址及事件监听配置

开发者需要提供一个 HTTPS 回调地址。并选定监听的事件类型。开放平台会将事件通过回调的方式推送给机器人。

![event\_subscription](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/webhook_new.b24ed4d6.png)

配置回调地址后，开放平台会对回调地址进行验证：

-   请求结构(Payload.d)

| **字段** | **描述** |
| --- | --- |
| plain\_token | 需要计算签名的字符串 |
| event\_ts | 计算签名使用时间戳 |

-   返回结果

| **字段** | **描述** |
| --- | --- |
| plain\_token | 需要计算签名的字符串 |
| signature | 签名 |

计算过程如下(golang)：

例如机器人账号

回调验证请求：

机器人应返回：
