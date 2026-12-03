---
source: https://developer.work.weixin.qq.com/document/path/94747
title: "添加客服账号"
---

添加客服账号，并可设置客服名称和头像。目前一家企业最多可添加**10个**客服账号。

**请求方式**: POST(**HTTPS**)

**请求地址**: https://qyapi.weixin.qq.com/cgi-bin/kf/account/add?access\_token=ACCESS\_TOKEN

**请求示例**

```
{
    "name": "新建的客服账号",
    "media_id": "294DpAog3YA5b9rTK4PjjfRfYLO0L5qpDHAJIzhhQ2jAEWjb9i661Q4lk8oFnPtmj"
}
```

**参数说明**:

| 参数 | 必须 | 类型 | 说明 |
| --- | --- | --- | --- |
| access\_token | 是 | string | 调用接口凭证 |
| name | 是 | string | 客服账号名称。不多于16个字符 |
| media\_id | 是 | string | 客服头像临时素材。可以调用[上传临时素材](#25551)接口获取。不多于128个字节 |

**权限说明**:  
仅允许微信客服的Secret所获取的access\_token调用。

**返回结果**:

```
{
    "errcode": 0,
    "errmsg": "ok",
    "open_kfid": "wkAJ2GCAAAZSfhHCt7IFSvLKtMPxyJTw"
}
```

**参数说明**:

| 参数 | 类型 | 说明 |
| --- | --- | --- |
| errcode | int32 | 返回码 |
| errmsg | string | 错误码描述 |
| open\_kfid | string | 新创建的客服账号ID |
