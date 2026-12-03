---
source: https://open.dingtalk.com/document/development/api-for-obtaining-the-creation-status-of-various-groups.md
title: "获取企业各类群组创建情况"
section: "服务端 API"
---

# 获取企业各类群组创建情况

调用本接口查询企业各类群组创建情况。  
**重要**

为统一数据资产管理体验，钉钉数据资产平台已整合原分散的数据服务。本接口及另外 60 个[数据资产类OpenAPI](https://open.dingtalk.com/document/dataopen/data-asset-interface-adjustment-description-1.md)已于 2023 年 9 月 1 日停止新权限申请，本文档同步迁入「历史文档」目录。

本接口仅保持现有功能，不再新增支持其他能力，说明如下：

* **未接入用户** ：请直接使用[钉钉数据资产平台](https://open.dingtalk.com/document/dataopen/dataopen-overview.md)获取数据服务。

* **已接入用户**：请评估业务情况，逐步切换至钉钉数据资产平台。

**说明**

本接口获取企业下截止到某天已创建的**部门群** 和**内部群**数量

## 权限

服务端API是以应用维度授权的，在调用接口前，确保已经为应用添加了接口权限。

|  应用类型   | 是否支持调用 |    权限申请方式    | API Explorer调试 |
|---------|--------|--------------|----------------|
| 企业内部应用  | 是      | **说明** 不支持新增 | ---            |
| 第三方企业应用 | 否      | **说明** 不支持新增 | ---            |
| 第三方个人应用 | 否      | **说明** 不支持新增 | ---            |

## 基本信息

**请求方式**：POST

**请求地址**：\`https://oapi.dingtalk.com/topapi/kac/datav/group/get\`

## Query参数

|      名称      |   类型   | 是否必填 |         示例值         |                                                        描述                                                        |
|--------------|--------|------|---------------------|------------------------------------------------------------------------------------------------------------------|
| access_token | String | 是    | 30c9a84136943eaxxxx | 调用该接口的应用凭证，通过[获取企业内部应用的access_token](https://open.dingtalk.com/document/development/obtain-orgapp-token.md)接口获取。 |

## Body参数

|   名称    |               类型               | 是否必填 |   示例值    |  描述   |
|---------|--------------------------------|------|----------|-------|
| request | GroupStatisticalSummaryRequest | 是    | <br />   | 请求对象。 |
| data_id | String                         | 是    | 20201202 | 日期标识。 |

## 返回参数

|       名称        |               类型                |     示例值      |   描述    |
|-----------------|---------------------------------|--------------|---------|
| result          | GroupStatisticalSummaryResponse | <br />       | 返回结果对象。 |
| inner_group_cnt | Number                          | 100          | 内部群数量。  |
| dept_group_cnt  | Number                          | 101          | 部门群数量。  |
| errcode         | Number                          | 0            | 返回码。    |
| errmsg          | String                          | ok           | 返回码描述。  |
| request_id      | String                          | 4ctboaibdr8r | 请求ID。   |

## 示例

**请求示例（HTTP）**


```http
POST https://oapi.dingtalk.com/topapi/kac/datav/group/get?access_token=ACCESS_TOKEN
```



请求正文


```json
{
  "request":{
    "data_id":"20201202"
  }
}
```



**请求示例（JAVA SDK）**


```java
DingTalkClient client = new DefaultDingTalkClient("https://oapi.dingtalk.com/topapi/kac/datav/group/get");
OapiKacDatavGroupGetRequest req = new OapiKacDatavGroupGetRequest();
GroupStatisticalSummaryRequest obj1 = new GroupStatisticalSummaryRequest();
obj1.setDataId("20201202");
req.setRequest(obj1);
OapiKacDatavGroupGetResponse rsp = client.execute(req, access_token);
System.out.println(rsp.getBody());
```



**返回示例**


```json
{
  "errcode": 0,
  "result": {
    "dept_group_cnt": 4,
    "inner_group_cnt": 12
  },
  "request_id": "4ctboaibdr8r"
}
```
