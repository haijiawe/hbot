---
source: https://open.dingtalk.com/document/development/callback-event-for-service-window-following-and-cancellation.md
title: "服务窗关注与取消回调"
section: "服务端 API"
---

# 服务窗关注与取消回调

本文介绍了服务窗的回调事件类型、数据推送，以及POST数据进行解密后，对POST参数的详细说明。  
**重要**

本接口已完成升级，后续将维持现有功能且不再新增能力。新用户请关注[服务窗事件](https://open.dingtalk.com/document/development/org-event-overview#b1e7c8d084d4e.md)

## 事件类型

服务窗包含如下事件类型：

|             事件类型             |     说明     |
|------------------------------|------------|
| ding_crm_service_subscribe   | 服务窗关注事件。   |
| ding_crm_service_unsubscribe | 服务窗取消关注事件。 |

## 数据推送

**POST数据解密后示例**：


```json
{
    "instanceIdList": [
        "946b6da5-47a6-xxxx852a655200f9",
        "946b6da5-47a6-xxxx852a612312f9"
    ],
    "instances": [
        {
            "instanceId": "ca99de48-aba7-xxxx4d82b789921a",
            "unionId": "zDLvntTqxxxxoiE",
            "userId": "onu6lbcqisxxxxolttp75u",
            "objectType": "crm_contact"
        }
    ],
    "TimeStamp": "14023842343204",
    "EventType": "ding_crm_service_unsubscribe"
}
```



**参数说明**：

|       参数       |                                                                      说明                                                                       |
|----------------|-----------------------------------------------------------------------------------------------------------------------------------------------|
| instanceIdList | 联系人实例ID列表，可通过[按照ID列表批量获取联系人数据](https://open.dingtalk.com/document/development/retrieves-contact-data-in-batches-based-on-the-id-list.md)接口获取。 |
| instances      | 联系人实例ID列表所对应的实例数据，包括instanceId和userId。                                                                                                        |
| EventType      | 事件类型： * **ding_crm_service_unsubscribe**：取消关注 * **ding_crm_service_subscribe**：关注                                                             |
| TimeStamp      | 时间戳。                                                                                                                                          |

## 相关文档

* [配置事件推送方式](https://open.dingtalk.com/document/development/configure-stream-push.md)
