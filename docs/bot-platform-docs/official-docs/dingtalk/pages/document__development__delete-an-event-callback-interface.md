---
source: https://open.dingtalk.com/document/development/delete-an-event-callback-interface.md
title: "删除事件回调接口"
section: "服务端 API"
---

# 删除事件回调接口

调用本接口删除事件回调接口。  
**重要**

本接口后续将维持现有功能且不再新增能力，已接入用户不受影响。

## 权限

|  应用类型   | 是否支持调用 |    权限申请方式    | API Explorer调试 |
|---------|--------|--------------|----------------|
| 企业内部应用  | 是      | **说明** 不支持新增 | ---            |
| 第三方企业应用 | 是      | **说明** 不支持新增 | ---            |
| 第三方个人应用 | 否      | **说明** 不支持新增 | ---            |

## 基本信息

**请求方式**：GET

**请求地址**：\`https://oapi.dingtalk.com/call_back/delete_call_back\`

## Query参数

|      名称      |   类型   | 是否必填 |   示例值    |                                                                                                                        描述                                                                                                                        |
|--------------|--------|------|----------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| access_token | String | 是    | 6d1bxxxx | 调用该接口的应用凭证。 * 企业内部应用可通过[获取企业内部应用的access_token](https://open.dingtalk.com/document/development/obtain-orgapp-token.md)接口获取。 * 第三方企业应用可通过[服务商获取第三方应用授权企业的access_token](https://open.dingtalk.com/document/development/obtain-isvapp-token.md)接口获取。 |

## 返回参数

|   名称    |   类型   | 示例值 |   描述   |
|---------|--------|-----|--------|
| errmsg  | String | ok  | 返回码描述。 |
| errcode | Number | 0   | 返回码。   |

## 示例

**请求示例（HTTP）**


```http
GET https://oapi.dingtalk.com/call_back/delete_call_back?access_token=ACCESS_TOKEN
```



**请求示例（JAVA SDK）**


```java
DingTalkClient client = new DefaultDingTalkClient("https://oapi.dingtalk.com/call_back/delete_call_back");
OapiCallBackDeleteCallBackRequest req = new OapiCallBackDeleteCallBackRequest();
req.setHttpMethod("GET");
OapiCallBackDeleteCallBackResponse rsp = client.execute(req, access_token);
System.out.println(rsp.getBody());
```



**返回示例**


```json
{
  "errcode":0,
  "errmsg":"ok"
}
```
