---
source: https://open.dingtalk.com/document/development/event-open-user-agreement-callback.md
title: "企业金融用户协议回调事件"
section: "事件订阅"
---

# 企业金融用户协议回调事件

<br />

## 事件信息

|------|------------------------------|
| 名称   | 值                            |
| 中文名称 | 企业金融用户协议回调事件                 |
| 英文名称 | open_user_agreement_callback |

## 功能描述

用户代扣签解约事件回调。首先调用该接口获取签约页面员工签约或解约代扣协议时，给对应归属的ISV应用定向推送回调。

## 支持应用类型

|---------|------------|--------|----------------|
| 应用类型    | Stream模式推送 | HTTP推送 | SyncHTTP/RDS推送 |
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
  "eventType": "open_user_agreement_callback",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "gmtValid": "2022-03-26 12:49:41",
    "gmtExpire": "2023-07-21 15:47:55",
    "messageType": "sign",
    "agreementNo": "141XXXXX15_2023XXXXXX07",
    "gmtSign": "2022-03-26 12:49:41",
    "payChannelAccountName": "*宝源",
    "payChannelAccountNo": "159***07",
    "subInstId": "944XXXXXXXXXX0250"
  }
}
```


SyncHTTP/RDS推送  
<br />

为RDS推送方式时，数据插入表open_sync_biz_data_medium中。  

### **biz_data数据示例(biz_type=157)**



```javascript
{
  "corp_id": "ding9f50b15bxxxx16741",
  "biz_id": "1663**35567",
  "biz_type": 157,
  "biz_data": {
    "eventId": "c7c7120f2c07419**ebdba0318c8",
    "gmtValid": "2022-03-26 12:49:41",
    "gmtExpire": "2023-07-21 15:47:55",
    "messageType": "sign",
    "syncAction": "open_user_agreement_callback",
    "agreementNo": "141XXXXX15_2023XXXXXX07",
    "gmtSign": "2022-03-26 12:49:41",
    "payChannelAccountName": "*宝源",
    "payChannelAccountNo": "159***07",
    "subInstId": "944XXXXXXXXXX0250"
  }
}
```
