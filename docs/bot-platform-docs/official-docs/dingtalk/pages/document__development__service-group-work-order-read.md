---
source: https://open.dingtalk.com/document/development/service-group-work-order-read.md
title: "服务群工单已读"
section: "事件订阅"
---

# 服务群工单已读

<br />

## 事件信息

|------|--------------------------|
| 名称   | 值                        |
| 中文名称 | 服务群工单已读                  |
| 英文名称 | servicegroup_ticket_read |

## 功能描述

服务群工单已读事件。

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
  "eventType": "servicegroup_ticket_read",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "eventBornTime": 1683533823336,
  "data": {
    "spiTicketModel": {
      "operateData": {
        "operate": "CREATE",
        "ticketSnapshot": {
          "takers": [
            {
              "unionId": "1111",
              "nickName": "张三"
            }
          ],
          "stage": "PROCESSING",
          "processor": {
            "unionId": "1111",
            "nickName": "张三"
          }
        }
      },
      "operateType": "READ",
      "operatorNickName": "张三",
      "operatorUnionId": "11111",
      "openTicketId": "ISeGR7JOP8IiE"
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
  "EventType": "servicegroup_ticket_read",
  "EventTime": 1663143335567,
  "CorpId": "ding9f50b15bxxxx16741",
  "BizId": "1663**35567",
  "eventId": "c7c7120f2c07419**ebdba0318c8",
  "spiTicketModel": {
    "operateData": {
      "operate": "CREATE",
      "ticketSnapshot": {
        "takers": [
          {
            "unionId": "1111",
            "nickName": "张三"
          }
        ],
        "stage": "PROCESSING",
        "processor": {
          "unionId": "1111",
          "nickName": "张三"
        }
      }
    },
    "operateType": "READ",
    "operatorNickName": "张三",
    "operatorUnionId": "11111",
    "openTicketId": "ISeGR7JOP8IiE"
  }
}
```
