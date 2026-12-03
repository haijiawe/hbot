---
source: https://open.dingtalk.com/document/development/bot-message-withdrawal-event.md
title: "机器人消息撤回事件"
section: "事件订阅"
---

# 机器人消息撤回事件

<br />

## 事件信息

|------|------------------|
| 名称   | 值                |
| 中文名称 | 机器人消息撤回事件        |
| 英文名称 | robot_msg_recall |

## 功能描述

开发者操作机器人发消息时，机器人消息被撤回可以通知到开发者。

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
  "eventType": "robot_msg_recall",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "unionId": "sdjkqwheda",
    "operatTime": 1654641965416,
    "robotCode": "dingnxkjdhasdw",
    "openConversationId": "cidajsddddashqwio",
    "userId": "manager",
    "processQueryKey": "dsadfsafaewsrdefe"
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
  "EventType": "robot_msg_recall",
  "EventTime": 1663143335567,
  "CorpId": "ding9f50b15bxxxx16741",
  "BizId": "1663**35567",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "OpenConversationId": "cidajsddddashqwio",
  "UserId": "manager",
  "OperatTime": 1654641965416,
  "UnionId": "sdjkqwheda",
  "ProcessQueryKey": "dsadfsafaewsrdefe",
  "RobotCode": "dingnxkjdhasdw"
}
```


SyncHTTP/RDS推送  
<br />

为RDS推送方式时，数据插入表open_sync_biz_data_medium中。  

### **biz_data数据示例(biz_type=261)**



```javascript
{
  "corp_id": "ding9f50b15bxxxx16741",
  "biz_id": "1663**35567",
  "biz_type": 261,
  "biz_data": {
    "eventId": "c7c7120f2c07419**ebdba0318c8",
    "OpenConversationId": "cidajsddddashqwio",
    "syncAction": "robot_msg_recall",
    "UserId": "manager",
    "OperatTime": 1654641965416,
    "UnionId": "sdjkqwheda",
    "ProcessQueryKey": "dsadfsafaewsrdefe",
    "RobotCode": "dingnxkjdhasdw"
  }
}
```
