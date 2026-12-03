---
source: https://developers.weixin.qq.com/doc/subscription/api/customer/message/api_typing.md
title: "客服输入状态"
---

# 客服输入状态

[调试诊断](https://developers.weixin.qq.com/console/devtools/debug?utm_source=api_tools)

> 接口应在服务器端调用，不可在前端（小程序、网页、APP等）直接调用，具体可参考[接口调用指南](/doc/oplatform/developers/dev/guide.md)。

接口英文名：typing

本接口用于设置客服输入状态。

小程序使用时，详见 [客服消息输入状态](/miniprogram/dev/framework/open-ability/customer-message/typing.md)。

## 1. 调用方式

### HTTPS 调用

```bash
POST https://api.weixin.qq.com/cgi-bin/message/custom/typing?access_token=ACCESS_TOKEN
```

### 云调用

- 调用方法：customerServiceMessage.setTyping

- 出入参和 HTTPS 调用相同，调用方式可查看 [云调用](/doc/oplatform/developers/dev/cloudCall.md) 说明文档。

### 第三方调用

- 本接口支持第三方平台代商家调用。

- 该接口所属的权限集 id 为：1、6、19、100-101

- 服务商获得其中之一权限集授权后，可通过使用 [authorizer_access_token](/doc/oplatform/developers/dev/AuthorizerAccessToken.md) 代商家进行调用，具体可查看 [第三方调用](/doc/oplatform/Third-party_Platforms/2.0/Before_Develop/call_interface.md) 说明文档。

## 2. 请求参数

### 查询参数 `Query String Parameters`

```json
[
  {
    "参数名": "access_token",
    "类型": "string",
    "必填": "是",
    "说明": "接口调用凭证，可使用 [access_token](/doc/subscription/api/base/api_getaccesstoken)、[authorizer_access_token](/doc/oplatform/openApi/ticket-token/api_getauthorizeraccesstoken.md)"
  }
]
```

### 请求体 `Request Payload`

```json
[
  {
    "参数名": "touser",
    "类型": "string",
    "必填": "是",
    "说明": "用户的 OpenID"
  },
  {
    "参数名": "command",
    "类型": "string",
    "必填": "是",
    "说明": "命令。Typing表示对用户下发\"正在输入\"状态\t；CancelTyping表示取消对用户的\"正在输入\"状态"
  },
  {
    "参数名": "businessid",
    "类型": "string",
    "必填": "否",
    "说明": "子商户 ID，普通账号无需填写"
  }
]
```

## 3. 返回参数

### 返回体 `Response Payload`

```json
[
  {
    "参数名": "errcode",
    "类型": "number",
    "说明": "错误码"
  },
  {
    "参数名": "errmsg",
    "类型": "string",
    "说明": "错误信息"
  }
]
```

## 4. 注意事项

### 注意

- 公众号和服务号调用时，请求地址为：`POST https://api.weixin.qq.com/cgi-bin/message/custom/typing?access_token=ACCESS_TOKEN`
- 小程序和小游戏调用时，请求地址为：`POST https://api.weixin.qq.com/cgi-bin/message/custom/business/typing?access_token=ACCESS_TOKEN ` 

## 5. 代码示例

请求示例

``` json
{ 
  "touser":"OPENID", 
  "command":"Typing"
}
```

返回示例

``` json
{
  "errcode": 0,
  "errmsg": "ok"
}
```

## 6. 错误码

以下是本接口的错误码列表，其他错误码可参考 [通用错误码](/doc/oplatform/developers/errCode/README.md)；调用接口遇到报错，可使用官方提供的 [API 诊断工具](https://developers.weixin.qq.com/console/devtools/debug?utm_source=api_errcode) 辅助定位和分析问题。

```json
[
  {
    "错误码": "-1",
    "错误描述": "system error",
    "解决方案": "系统繁忙，此时请开发者稍候再试"
  },
  {
    "错误码": "40001",
    "错误描述": "invalid credential  access_token isinvalid or not latest",
    "解决方案": "获取 access_token 时 AppSecret 错误，或者 access_token 无效。请开发者认真比对 AppSecret 的正确性，或查看是否正在为恰当的公众号调用接口"
  },
  {
    "错误码": "40200",
    "错误描述": "invalid account type",
    "解决方案": "账号类型不符合要求"
  },
  {
    "错误码": "45072",
    "错误描述": "invalid command",
    "解决方案": "command字段取值不对"
  },
  {
    "错误码": "45080",
    "错误描述": "need sending message to user  orrecving message from user in the last 30 seconds before typing",
    "解决方案": "下发输入状态，需要之前30秒内跟用户有过消息交互"
  },
  {
    "错误码": "45081",
    "错误描述": "you are already typing",
    "解决方案": "已经在输入状态，不可重复下发"
  }
]
```

## 7. 适用范围

本接口在不同账号类型下的可调用情况：

```json
[
  {
    "小程序": "✔",
    "公众号": "仅认证",
    "服务号": "仅认证",
    "小游戏": "✔"
  }
]
```

- ✔：该账号可调用此接口。
- 仅认证：表示仅允许企业主体已认证账号调用，未认证或不支持认证的账号无法调用。
- 其他未明确声明的账号类型，如无特殊说明，均不可调用此接口。
