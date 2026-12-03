---
source: https://open.dingtalk.com/document/development/event-subscription-group-session-changes-name-group.md
title: "群会话更换群名称"
section: "事件订阅"
---

# 群会话更换群名称

<br />

## 事件信息

|  名称  |         值         |
|------|-------------------|
| 中文名称 | 群会话更换群名称          |
| 英文名称 | chat_update_title |

## 功能描述

<br />

开发者监听群回调事件可以更及时地响应群的变化，与业务集成。eventType为chat_update_title，表示群会话更换群名称事件。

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
  "eventType": "chat_update_title",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "timeStamp": 1608027247528,
    "chatId": "chat676e50a07xxxx",
    "corpId": "dinge8a56572f80bxxxx",
    "operatorUnionId": "ZPbvHDqDOxxxxLLtBDplS",
    "title": "开放平台",
    "openConversationId": "cidmfWxxxx",
    "operator": "user456"
  }
}
```
