---
source: https://open.dingtalk.com/document/development/service-group-custom-form-update-instance.md
title: "服务群自定义表单更新实例"
section: "事件订阅"
---

# 服务群自定义表单更新实例

<br />

## 事件信息

|------|---------------------------------|
| 名称   | 值                               |
| 中文名称 | 服务群自定义表单更新实例                    |
| 英文名称 | servicegroup_custom_object_edit |

## 功能描述

服务群自定义表单更新实例推送的数据。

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
  "eventType": "servicegroup_custom_object_edit",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "spiCrmModel": {
      "openTeamId": "iPXXXXxxxxxx",
      "externalBizId": "XXxxxxxx",
      "formScene": "DING_CUSTOMER",
      "openDataInstanceId": "8Cxxxxxxxxxx",
      "operateType": "EDIT_CUSTOM",
      "operatorNickName": "李四",
      "formData": {
        "belongCustomerId": "eOGxxxxxxxxxxxxx"
      },
      "operatorUnionId": "4kxxxxxxxxxx"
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
  "EventType": "servicegroup_custom_object_edit",
  "EventTime": 1663143335567,
  "CorpId": "ding9f50b15bxxxx16741",
  "BizId": "1663**35567",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "spiCrmModel": {
    "openTeamId": "iPXXXXxxxxxx",
    "externalBizId": "XXxxxxxx",
    "formScene": "DING_CUSTOMER",
    "openDataInstanceId": "8Cxxxxxxxxxx",
    "operateType": "EDIT_CUSTOM",
    "operatorNickName": "李四",
    "formData": {
      "belong_customer_id": "eOGxxxxxxxxxxxxx"
    },
    "operatorUnionId": "4kxxxxxxxxxx"
  }
}
```
