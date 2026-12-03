---
source: https://open.dingtalk.com/document/development/group-templates-are-enabled-or-disabled.md
title: "群模板被启用或停用"
section: "事件订阅"
---

# 群模板被启用或停用

<br />

## 事件信息

|------|----------------------|
| 名称   | 值                    |
| 中文名称 | 群模板被启用或停用            |
| 英文名称 | chat_template_change |

## 功能描述

群模板被启用或停用时，给订阅了该事件的开发者推送的数据。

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
  "eventType": "chat_template_change",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "timeStamp": 43535463645,
    "operatorUnionId": "evdsxxx",
    "templateId": "1111abcd-1234-1234-dcba-123456789012",
    "changedTimeStamp": 43535463645,
    "openConversationId": "cidff2312123ee",
    "operator": "manager0112",
    "status": "on"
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
  "EventType": "chat_template_change",
  "EventTime": 1663143335567,
  "CorpId": "ding9f50b15bxxxx16741",
  "BizId": "1663**35567",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "timeStamp": 43535463645,
  "operatorUnionId": "evdsxxx",
  "templateId": "1111abcd-1234-1234-dcba-123456789012",
  "changedTimeStamp": 43535463645,
  "openConversationId": "cidff2312123ee",
  "operator": "manager0112",
  "status": "on"
}
```


SyncHTTP/RDS推送  
<br />

为RDS推送方式时，数据插入表open_sync_biz_data_medium中。  

### **biz_data数据示例(biz_type=306)**



```javascript
{
  "corp_id": "ding9f50b15bxxxx16741",
  "biz_id": "1663**35567",
  "biz_type": 306,
  "biz_data": {
    "timeStamp": 43535463645,
    "eventId": "c7c7120f2c07419**ebdba0318c8",
    "syncAction": "chat_template_change",
    "operatorUnionId": "evdsxxx",
    "templateId": "1111abcd-1234-1234-dcba-123456789012",
    "changedTimeStamp": 43535463645,
    "openConversationId": "cidff2312123ee",
    "operator": "manager0112",
    "status": "on"
  }
}
```
