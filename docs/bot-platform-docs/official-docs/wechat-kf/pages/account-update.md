---
source: https://developer.work.weixin.qq.com/document/path/94884
title: "修改客服账号"
---

修改已有的客服账号，可修改客服名称和头像。

**请求方式**: POST(**HTTPS**)

**请求地址**: https://qyapi.weixin.qq.com/cgi-bin/kf/account/update?access\_token=ACCESS\_TOKEN

**请求示例**

```
{
    "open_kfid": "wkAJ2GCAAAZSfhHCt7IFSvLKtMPxyJTw",
    "name": "修改客服名",
    "media_id": "294DpAog3YA5b9rTK4PjjfRfYLO0L5qpDHAJIzhhQ2jAEWjb9i661Q4lk8oFnPtmj"
}
```

**参数说明**:

| 参数 | 必须 | 类型 | 说明 |
| --- | --- | --- | --- |
| access\_token | 是 | string | 调用接口凭证 |
| open\_kfid | 是 | string | 要修改的客服账号ID。不多于64字节 |
| name | 否 | string | 新的客服账号名称，如不需要修改可不填。不多于16个字符 |
| media\_id | 否 | string | 新的客服头像临时素材，如不需要修改可不填。可以调用[上传临时素材](#25551)接口获取。不多于128个字节 |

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
