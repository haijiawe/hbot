---
source: https://open.dingtalk.com/document/development/group-session-dismiss-group-stream.md
title: "群会话解散群"
section: "事件订阅"
---

# 群会话解散群

<br />

## 事件信息

|  名称  |      值       |
|------|--------------|
| 中文名称 | 群会话解散群       |
| 英文名称 | chat_disband |

## 功能描述

<br />

开发者监听群回调事件可以更及时地响应群的变化，与业务集成。eventType为chat_disband，表示群会话解散事件。

<br />

## 支持应用类型

|  应用类型   | 是否支持 |
|---------|------|
| 企业内部应用  | 支持   |
| 第三方企业应用 | 支持   |

## **事件体描述**

### header部分

### data部分(事件业务信息)

### **事件体数据示例如下:**



```javascript
{
  "eventUnifiedAppId": "bbb381b6-f01xxxxx58daac",
  "eventCorpId": "ding9f50b15bxxxx16741",
  "eventType": "chat_disband",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "timeStamp": 1608030111461,
    "chatId": "chat7795eead80xxxx5",
    "corpId": "dinge8a58ffxxxxxx884",
    "operatorUnionId": "Hq59gzyaaX2UZpxxxx",
    "openConversationId": "cid1MFt2YA6gAxxxxx",
    "operator": "user12345"
  }
}
```
