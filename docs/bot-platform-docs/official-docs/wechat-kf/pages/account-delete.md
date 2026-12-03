---
source: https://developer.work.weixin.qq.com/document/path/94749
title: "删除客服账号"
---

删除已有的客服账号

**请求方式**: POST(**HTTPS**)

**请求地址**: https://qyapi.weixin.qq.com/cgi-bin/kf/account/del?access\_token=ACCESS\_TOKEN

**请求示例**

```
{
    "open_kfid": "wkAJ2GCAAAZSfhHCt7IFSvLKtMPxyJTw"
}
```

**参数说明**:

| 参数 | 必须 | 类型 | 说明 |
| --- | --- | --- | --- |
| access\_token | 是 | string | 调用接口凭证 |
| open\_kfid | 是 | string | 客服账号ID。不多于64字节 |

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
