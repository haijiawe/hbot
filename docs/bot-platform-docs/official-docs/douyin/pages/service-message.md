---
source: https://developer.open-douyin.com/docs/resource/zh-CN/mini-app/develop/server/reach-marketing/instant-message/private-message/service-message
title: "抖音 IM 客服私信能力"
---

[开发](/docs/resource/zh-CN/mini-app/develop/tutorial/codelabs)/[服务端 OpenAPI](/docs/resource/zh-CN/mini-app/develop/server/server-api-introduction)/[触达与营销](/docs/resource/zh-CN/mini-app/develop/server/reach-marketing/subscribe-notification/notify-user-v2)/[私信和群聊](/docs/resource/zh-CN/mini-app/develop/server/reach-marketing/instant-message/private-message/send-message)/[私信管理](/docs/resource/zh-CN/mini-app/develop/server/reach-marketing/instant-message/private-message/send-message)

# 抖音 IM 客服私信能力 收藏 我的收藏

该接口用于发送客服消息。

## 使用限制

发送客服私信接口仅支持回复用户咨询，开发者须配置实现接收 webhook 回调的能力，在收到 webhook 事件后方可进行回复。详情请参见[客服私信](/docs/resource/zh-CN/mini-app/develop/functional-plug-in/customer-service/private-message)。

## 接口说明

目前支持发送气泡

## 基本信息

| HTTP URL | https://open.douyin.com/im/send/customer/service/msg/ | | | |
| --- | --- | --- | --- | --- |
| HTTP Method | POST | | | |
| Scope | im.customer.message | | | |
| 权限要求 | 不需要用户授权 | | | |

## 请求头

| **名称** | **类型** | **必填** | **描述** |
| --- | --- | --- | --- |
| Content-Type | string | 是 | 固定值 application/json |
| access-token | string | 是 | 调用 [生成 client\_token](/docs/resource/zh-CN/dop/develop/openapi/account-permission/client-token) 生成的 token，此 token 不需要用户授权。  示例: `clt.1d1021d2aee3d41fee2d2add43456badMFZnrhFhfWotu3Ecuiuka27L56lr` |

## 请求参数

### Query 请求

| **名称** | **类型** | **是否必填** | **描述** | **示例值** |
| --- | --- | --- | --- | --- |
| open\_id | string | 是 | ba253642-0590-40bc-9bdf-9a1334b94059  客服私信 webhook 能力 sp\_uid 客服的 openId | 客服号 openid |

### Body 请求

| **名称** | **类型** | **是否必填** | **示例值** | **描述** |
| --- | --- | --- | --- | --- |
| conversion\_id | string | 是 | @8hxdhauTCMppanGnM4ltGM780mDqPP+KPpR0qQOmLVAXb/T060zdRmYqig357zEBq6CZRp4NVe6qLIJW/V/x1w==  客服私信 webhook 能力 conversation\_short\_id 会话ID | 会话ID |
| send\_url | string | 否 | sslocal://webcast\_webview?previousPage=chat&show\_more\_button=1&enableSecLink=1&secLinkScene=im&hide\_nav\_bar=1&status\_bar\_color=white&\_\_live\_platform\_\_=webcast&trans\_status\_bar=1&web\_bg\_color=ffffff&url=https%3A%2F%2Ftosv.boe.byted.org%2Fobj%2Fgecko-internal%2Fies%2Fwallet%2Ffalcon%2Fwallet\_h5\_douyin%2Fpage%2Fopen\_pay%2Findex.html%3Fenter\_from%3Dlink\_pay%26mp\_id%3Dttcfdb45650e33350%26order\_id%3D7124223409XXX4937260%26order\_token%3DCgwXXXX2HBjXIyAEKAESTgpMs6CnhOhqVy2B6mD4uXXXazaaV%252BnT6O%252F%252F3aju30bXXXXqeUYklrZD2l24Qdr3QbRnlwPDkdbGYOAEv3HwIETZnaaaDeoNxenDno9BhoA.L | 支付链接，必传 |
| to\_user\_id | string | 是 | ba253642-0590-40bc-9bdf-9a1324b94059  客服私信 webhook 能力 customer\_uid 用户的 openid | 用户的 openid |
| msg\_type | i64 | 是 | 1 | 1-发送支付链接 2-发送支付成功 |

## 请求示例

```
curl -X POST '{{url}}im/send/customer/service/msg/?open_id=m6ZWqwSN.flXvpQ0'
  -H 'Content-Type:application/json'
  -H 'access-token:{{clienttoken}}'
  --data '{"conversion_id":"@4F9R0vKUDsthbXTzOI1qGaD6umLoPvqCO5R5rwygKlMWZ/n73njbQGAsjAv/6TcHHiGVs3/DCjtHNt3ax3IzRw==","send_url":"sslocal://webcast_webview?previousPage=chat&show_more_button=1&enableSecLink=1&secLinkScene=im&hide_nav_bar=1&status_bar_color=white&__live_platform__=webcast&trans_status_bar=1&web_bg_color=ffffff&url=https%3A%2F%2Ftosv.boe.byted.org%2Fobj%2Fgecko-internal%2Fies%2Fwallet%2Ffalcon%2Fwallet_h5_douyin%2Fpage%2Fopen_pay%2Findex.html%3Fenter_from%3Dlink_pay%26mp_id%3Dttcfdbb96650e33350%26order_id%3D7124223409264937260%26order_token%3DCgwIARC2HBjXIyAEKAESTgpMs6CnhOhqVy2B6mD4uQWjazaaV%252BnT6O%252F%252F3aju30bk3Ix6qeUYklrZD2l24Qdr3QbRnlwPDkdbGYOAEv3HwIETZnQHdDeoNxenDno9BhoA.L",
"to_user_id":"9eMmlmrIzcr-i96V","msg_type":2}'
```

## 响应参数

| **名称** | **类型** | **描述** | **示例值** |
| --- | --- | --- | --- |
| status | int64 | 状态 | 0，默认是0 |
| data | object | 错误信息 |  |
| extra | object | 错误信息 |  |

## 响应示例

### 正常示例

```
{
  "status": 0,
  "extra": {
    "logid": "2022081716099010212199208250A0082",
    "error_code": 0,
    "description": "",
    "sub_error_code": 0,
    "sub_description": "",
    "now": 1660726682
  },
  "data": {
    "error_code": 0,
    "description": ""
  }
}
```

### 异常示例

```
{
  "data": {
    "error_code": 2100005,
    "description": "参数不合法"
  },
  "extra": {
    "sub_error_code": 0,
    "sub_description": "open_id must have a value",
    "logid": "202208171659111102101071324E09D849",
    "now": 1660726753735,
    "error_code": 2100005,
    "description": "参数不合法"
  }
}
```

## 错误码

| 错误码 | 错误描述 |
| --- | --- |
| 2100004 | 内部服务错误 |
| 2100005 | 参数错误 |
| 2121000 | IM 服务错误 |
| 2121001 | 入参错误，校验失败 |
| 2121003 | 消息接收方或发送方填写错误 |
| 2121004 | 消息接收方或发送方没有权限 |
| 2121005 | 链接不合法 |
| 2121006 | 客服号未授权 |

该文档是否有帮助？

有帮助

无帮助

[上一篇：](/docs/resource)[下一篇：小程序文档指引](/docs/resource/zh-CN/mini-app/introduction/usage-guide)
