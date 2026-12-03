---
source: https://developer.work.weixin.qq.com/document/path/96020
title: "撤回消息"
---

支持撤回**2分钟内**通过[发送消息](#25217)和[发送客服欢迎语](#34858)发送的微信客服消息。

**请求方式**: POST(**HTTPS**)

**请求地址**: https://qyapi.weixin.qq.com/cgi-bin/kf/recall\_msg?access\_token=ACCESS\_TOKEN

**请求实例**:

```
{
	"msgid": "MSGID",
	"open_kfid": "KFID"
}
```

**参数说明：**

| 参数 | 是否必须 | 说明 |
| --- | --- | --- |
| access\_token | 是 | 调用接口凭证 |
| msgid | 是 | 需要撤回的消息msgid |
| open\_kfid | 否 | 客服账号ID。如果发消息的请求json指定了msgid，则需要填此参数 |

**权限说明**:  
仅允许微信客服的Secret所获取的access\_token调用。

**返回结果**:

```
{
    "errcode": 0,
    "errmsg": "ok"
}
```

**参数说明**:

| 参数 | 类型 | 说明 |
| --- | --- | --- |
| errcode | int32 | 返回码 |
| errmsg | string | 错误码描述 |
