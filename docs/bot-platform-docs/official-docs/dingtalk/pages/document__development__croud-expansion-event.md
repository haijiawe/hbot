---
source: https://open.dingtalk.com/document/development/croud-expansion-event.md
title: "群扩展事件"
section: "事件订阅"
---

# 群扩展事件

本文介绍了群扩展事件回调的RDS和SyncHTTP推送的数据格式。  

## 数据表

| **主键（id）** | **订阅者ID（** subscribe_id**）** | **企业ID（** corp_id**）** |  **业务ID（** biz_id**）**   | **业务类型（** biz_type**）** |     说明     |
|------------|------------------------------|------------------------|--------------------------|-------------------------|------------|
| 158        | xxxxx_0                      | corpxxxx               | 详见下方biz_type=158的数据格式解释。 | 158                     | 群内安装群扩展事件。 |
| 159        | xxxxx_0                      | corpxxxx               | 详见下方biz_type=159的数据格式解释。 | 159                     | 群内卸载群扩展事件。 |

## biz_type=158

当biz_type=158时，数据为群内安装群扩展相关数据。

该数据为群内安装群扩展的数据推送，插入表open_sync_biz_data_medium中。

|  **字段**  |         **说明**         |
|----------|------------------------|
| corp_id  | 企业corpId。              |
| biz_id   | 无业务意义，幂等。              |
| biz_type | 固定值158，表示群内安装群扩展的相关数据。 |
| biz_data | 数据为Json格式。             |

biz_data数据如下：


```
{
  "syncAction": "im_cool_app_install",
  "OpenConversationCorpId": "ding9bd1bfb59xxxxxxxxxxxxxxxxxxx",
  "OperateTime": "1641866135051",
  "OpenConversationId": "cidT461wC7yvGJxxxxxxxxxxxxxx",
  "CoolAppCode": "COOLAPP-1-1018xxxxxxxxxxxxxxxx",
  "RobotCode": "rBLBXuiaA2rn3xxxxxxxxxxxxxx"
}
```



字段说明：

|           参数           |  数据类型  |      说明      |
|------------------------|--------|--------------|
| syncAction             | String | 事件类型。        |
| OpenConversationCorpId | String | 群会话企业corpId。 |
| OperateTime            | String | 操作时间。        |
| OpenConversationId     | String | 群加密会话ID。     |
| CoolAppCode            | String | 群扩展code。     |
| RobotCode              | String | 机器人code。     |

## biz_type=159

当biz_type=159时，数据为群内卸载群扩展相关数据。

该数据为群内卸载群扩展的数据推送，插入表open_sync_biz_data_medium中。

|  **字段**  |         **说明**         |
|----------|------------------------|
| corp_id  | 企业corpId。              |
| biz_id   | 无业务意义，幂等。              |
| biz_type | 固定值159，表示群内卸载群扩展的相关数据。 |
| biz_data | 数据为Json格式。             |

biz_data数据如下：


```
{
  "syncAction": "im_cool_app_uninstall",
  "OpenConversationCorpId": "ding9bd1bfb59xxxxxxxxxxxxxxxxxxx",
  "OperateTime": "1641866135051",
  "OpenConversationId": "cidT461wC7yvGJxxxxxxxxxxxxxx",
  "CoolAppCode": "COOLAPP-1-1018xxxxxxxxxxxxxxxx",
  "RobotCode": "rBLBXuiaA2rn3xxxxxxxxxxxxxx"
}
```



字段说明：

|           参数           |  数据类型  |      说明      |
|------------------------|--------|--------------|
| syncAction             | String | 事件类型。        |
| OpenConversationCorpId | String | 群会话企业corpId。 |
| OperateTime            | String | 操作时间。        |
| OpenConversationId     | String | 群加密会话ID。     |
| CoolAppCode            | String | 群扩展code。     |
| RobotCode              | String | 机器人code。     |
