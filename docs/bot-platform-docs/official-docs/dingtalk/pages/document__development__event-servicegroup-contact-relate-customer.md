---
source: https://open.dingtalk.com/document/development/event-servicegroup-contact-relate-customer.md
title: "服务群联系人关联客户"
section: "事件订阅"
---

# 服务群联系人关联客户

<br />

## 事件信息

|------|--------------------------------------|
| 名称   | 值                                    |
| 中文名称 | 服务群联系人关联客户                           |
| 英文名称 | servicegroup_contact_relate_customer |

## 功能描述

服务群联系人关联客户事件推送的数据内容。

## 支持应用类型

|--------|------------|--------|----------------|
| 应用类型   | Stream模式推送 | HTTP推送 | SyncHTTP/RDS推送 |
| 企业内部应用 | 支持         | 支持     | 不支持            |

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
  "eventType": "servicegroup_contact_relate_customer",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "spiCrmModel": {
      "openTeamId": "iPxxxxxxxx",
      "externalBizId": "iPxxxxxxxxxxxx",
      "formScene": "DING_JOIN_GROUP",
      "openDataInstanceId": "qsxxxxxxxxxxx",
      "operateType": "CONTACT_JOIN_GROUP_FORM",
      "operatorNickName": "李四",
      "formData": {
        "belongCustomerId": "xxxxxxx"
      },
      "operatorUnionId": "4kIxxxxxxxxxxxxxxxxx"
    }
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
  "EventType": "servicegroup_contact_relate_customer",
  "EventTime": 1663143335567,
  "CorpId": "ding9f50b15bxxxx16741",
  "BizId": "1663**35567",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "spiCrmModel": {
    "openTeamId": "iPxxxxxxxx",
    "externalBizId": "iPxxxxxxxxxxxx",
    "formScene": "DING_JOIN_GROUP",
    "openDataInstanceId": "qsxxxxxxxxxxx",
    "operateType": "CONTACT_JOIN_GROUP_FORM",
    "operatorNickName": "李四",
    "formData": {
      "belong_customer_id": "xxxxxxx"
    },
    "operatorUnionId": "4kIxxxxxxxxxxxxxxxxx"
  }
}
```
