---
source: https://developer.open-douyin.com/docs/resource/zh-CN/mini-app/develop/server/basic-abilities/interface-request-credential/non-user-authorization/get-client_token
title: "获取应用授权调用凭证"
---

# 接口说明

该接口用于获取接口调用的凭证 client\_token。该接口适用于**抖音**授权；​

### 业务场景

client\_token 用于**不需要用户授权**就可以调用的接口。

### 注意事项

* client\_token 的有效时间为 2 个小时，重复获取 client\_token 后会使上次的 client\_token 失效（但有 5 分钟的缓冲时间，连续多次获取 client\_token 只会保留最新的两个 client\_token）。
* 禁止频繁调用 access-token 接口（频控规则：5 分钟内超过 500 次接口调用，接口报错，错误码 10020）。
* **正式上线后，测试环境不能使用正式的client\_key,client\_secret获取token，否则会导致线上正式环境的token失效，影响线上业务。**

# 基本信息

| 名称 | 描述 |
| --- | --- |
| HTTP URL | https://open.douyin.com/oauth/client\_token/ |
| HTTP Method | POST |

# 请求参数

请求头

content-type必填String

示例：application/json

固定值"application/json"

Body

client\_key必填String

示例：ttxxxxxx

应用唯一标识。获取方式参考：

* 小程序：[通用参数](https://developer.open-douyin.com/docs/resource/zh-CN/mini-app/develop/server/general-param)；
* 移动网站应用：[通用参数](https://developer.open-douyin.com/docs/resource/zh-CN/dop/develop/openapi/common-params)

client\_secret必填String

示例：7802f4e6f243e659d51135445fe\*\*\*\*\*\*

应用的密钥，用于获取接口调用凭证。获取方式参考：

* 小程序：[通用参数](https://developer.open-douyin.com/docs/resource/zh-CN/mini-app/develop/server/general-param)；
* 移动网站应用：[通用参数](https://developer.open-douyin.com/docs/resource/zh-CN/dop/develop/openapi/common-params)

grant\_type必填String

示例：client\_credential

固定值“client\_credential”

请求示例

```
curl --location 'https://open.douyin.com/oauth/client_token/' \
--header 'Content-Type: application/json' \
--data '{
    "grant_type": "client_credential",
    "client_key": "ttxxxxxx",
    "client_secret": "7802f4e6f243e659d51135445fe********"
}'
```

# 响应参数

Body展开全部子属性

dataStruct

展开子属性

messageString

示例：success

请求响应

响应示例

正常响应示例异常响应示例

```
{
  "data": {
    "access_token": "clt.75c380db41e815978a733994d96f5d23RqilUxH48iobyWhbIOQFo******",
    "description": "",
    "error_code": 0,
    "expires_in": 7200
  },
  "message": "success"
}
```

切换单列布局

# 错误码

| HTTP 状态码 | 错误码 | 错误码描述 | 排查建议 |
| --- | --- | --- | --- |
| 200 | 10002 | 参数错误 | 检查参数是否漏传 |
| 200 | 10003 | client\_key 不存在 | 检查 client\_key 参数是否正确 |
| 200 | 10013 | client\_key 或者 client\_secret 报错 | 检查 client\_key 和 client\_secret 是否正确 |
