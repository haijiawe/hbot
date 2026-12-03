---
source: https://open.dingtalk.com/document/development/group-session-disband-group.md
title: "群会话解散群"
section: "事件订阅"
---

# 群会话解散群

<br />

## 事件信息

|------|--------------|
| 名称   | 值            |
| 中文名称 | 群会话解散群       |
| 英文名称 | chat_disband |

## 功能描述

开发者监听群回调事件可以更及时地响应群的变化，与业务集成。群会话解散事件推送数据说明。

## 支持应用类型

|---------|------------|--------|----------------|
| 应用类型    | Stream模式推送 | HTTP推送 | SyncHTTP/RDS推送 |
| 企业内部应用  | 支持         | 支持     | 不支持            |
| 第三方企业应用 | 支持         | 不支持    | 支持             |

<br />

## 事件体描述

Stream模式推送  
<br />

<br />

<br />

### **事件体示例**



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


HTTP推送  
<br />

<br />

<br />

### **事件体示例**



```javascript
{
  "EventType": "chat_disband",
  "EventTime": 1663143335567,
  "CorpId": "ding9f50b15bxxxx16741",
  "BizId": "1663**35567",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "timeStamp": 1608030111461,
  "chatId": "chat7795eead80xxxx5",
  "corpId": "dinge8a58ffxxxxxx884",
  "operatorUnionId": "Hq59gzyaaX2UZpxxxx",
  "openConversationId": "cid1MFt2YA6gAxxxxx",
  "operator": "user12345"
}
```


SyncHTTP/RDS推送  
<br />

为RDS推送方式时，数据插入表open_sync_biz_data_medium中。  

### **biz_data数据示例(biz_type=182)**



```javascript
{
  "corp_id": "ding9f50b15bxxxx16741",
  "biz_id": "1663**35567",
  "biz_type": 182,
  "biz_data": {
    "timeStamp": 1608030111461,
    "eventId": "c7c7120f2c07419**ebdba0318c8",
    "chatId": "chat7795eead80xxxx5",
    "corpId": "dinge8a58ffxxxxxx884",
    "syncAction": "chat_disband",
    "operatorUnionId": "Hq59gzyaaX2UZpxxxx",
    "openConversationId": "cid1MFt2YA6gAxxxxx",
    "operator": "user12345"
  }
}
```
