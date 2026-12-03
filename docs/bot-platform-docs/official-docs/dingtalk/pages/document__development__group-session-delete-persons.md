---
source: https://open.dingtalk.com/document/development/group-session-delete-persons.md
title: "群会话删除人员"
section: "事件订阅"
---

# 群会话删除人员

<br />

## 事件信息

|------|--------------------|
| 名称   | 值                  |
| 中文名称 | 群会话删除人员            |
| 英文名称 | chat_remove_member |

## 功能描述

开发者监听群回调事件可以更及时地响应群的变化，与业务集成。该文档为群会话删除人员事件推送数据说明。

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
  "eventType": "chat_remove_member",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "timeStamp": 1608027106990,
    "unionId": [
      "3rBUxxxQiEiE"
    ],
    "chatId": "chat28367b03e4b4ca4b5074e1dbfb5d6088",
    "corpId": "dinge8a56572f80bxxxx",
    "operatorUnionId": "iis6fGqqqt87xxxxiEiE",
    "userId": [
      "user456"
    ],
    "openConversationId": "iis6fGqqqt87xxxxiEiE",
    "operator": "10203029011219896"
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
  "EventType": "chat_remove_member",
  "EventTime": 1663143335567,
  "CorpId": "ding9f50b15bxxxx16741",
  "BizId": "1663**35567",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "timeStamp": 1608027106990,
  "unionId": [
    "3rBUxxxQiEiE"
  ],
  "chatId": "chat28367b03e4b4ca4b5074e1dbfb5d6088",
  "corpId": "dinge8a56572f80bxxxx",
  "operatorUnionId": "iis6fGqqqt87xxxxiEiE",
  "userId": [
    "user456"
  ],
  "openConversationId": "iis6fGqqqt87xxxxiEiE",
  "operator": "10203029011219896"
}
```


SyncHTTP/RDS推送  
<br />

为RDS推送方式时，数据插入表open_sync_biz_data_medium中。  

### **biz_data数据示例(biz_type=178)**



```javascript
{
  "corp_id": "ding9f50b15bxxxx16741",
  "biz_id": "1663**35567",
  "biz_type": 178,
  "biz_data": {
    "timeStamp": 1608027106990,
    "eventId": "c7c7120f2c07419**ebdba0318c8",
    "unionId": [
      "3rBUxxxQiEiE"
    ],
    "chatId": "chat28367b03e4b4ca4b5074e1dbfb5d6088",
    "corpId": "dinge8a56572f80bxxxx",
    "syncAction": "chat_remove_member",
    "operatorUnionId": "iis6fGqqqt87xxxxiEiE",
    "userId": [
      "user456"
    ],
    "openConversationId": "iis6fGqqqt87xxxxiEiE",
    "operator": "10203029011219896"
  }
}
```
