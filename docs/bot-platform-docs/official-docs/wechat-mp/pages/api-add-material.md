---
source: https://developers.weixin.qq.com/doc/subscription/api/material/permanent/api_addmaterial.md
title: "上传永久素材"
---

# 上传永久素材

[调试诊断](https://developers.weixin.qq.com/console/devtools/debug?utm_source=api_tools)

> 接口应在服务器端调用，不可在前端（小程序、网页、APP等）直接调用，具体可参考[接口调用指南](/doc/oplatform/developers/dev/guide.md)。

接口英文名：addMaterial

本接口用于新增图片/语音/视频等类型的永久素材。

## 1. 调用方式

### HTTPS 调用

```bash
POST https://api.weixin.qq.com/cgi-bin/material/add_material?access_token=ACCESS_TOKEN&type=video
```

### 云调用

- 调用方法：officialAccount.material.addMaterial

- 出入参和 HTTPS 调用相同，调用方式可查看 [云调用](/doc/oplatform/developers/dev/cloudCall.md) 说明文档。

### 第三方调用

- 本接口支持第三方平台代商家调用。

- 该接口所属的权限集 id 为：11、100

- 服务商获得其中之一权限集授权后，可通过使用 [authorizer_access_token](/doc/oplatform/developers/dev/AuthorizerAccessToken.md) 代商家进行调用，具体可查看 [第三方调用](/doc/oplatform/Third-party_Platforms/2.0/Before_Develop/call_interface.md) 说明文档。

## 2. 请求参数

### 查询参数 `Query String Parameters`

```json
[
  {
    "参数名": "access_token",
    "类型": "string",
    "必填": "是",
    "示例": "ACCESS_TOKEN",
    "说明": "接口调用凭证，可使用 [access_token](/doc/subscription/api/base/api_getaccesstoken)、[authorizer_access_token](/doc/oplatform/openApi/ticket-token/api_getauthorizeraccesstoken.md)"
  },
  {
    "参数名": "type",
    "类型": "string",
    "必填": "是",
    "示例": "video",
    "说明": "媒体类型，图片（image）、语音（voice）、视频（video）和缩略图（thumb）"
  }
]
```

### 请求体 `Request Payload`

```json
[
  {
    "参数名": "media",
    "类型": "formdata",
    "必填": "是",
    "说明": "媒体文件标识"
  },
  {
    "参数名": "description",
    "类型": "object",
    "必填": "否",
    "说明": "素材描述信息，上传视频素材时需要"
  }
]
```

### Body.description `Object Payload`

素材描述信息，上传视频素材时需要

```json
[
  {
    "参数名": "title",
    "类型": "string",
    "必填": "否",
    "示例": "视频标题",
    "说明": "视频素材描述标题"
  },
  {
    "参数名": "introduction",
    "类型": "string",
    "必填": "否",
    "示例": "视频简介",
    "说明": "视频素材描述简介"
  }
]
```

## 3. 返回参数

### 返回体 `Response Payload`

```json
[
  {
    "参数名": "media_id",
    "类型": "string",
    "说明": "新增的永久素材media_id"
  },
  {
    "参数名": "url",
    "类型": "string",
    "说明": "图片素材URL(仅图片返回)"
  }
]
```

## 4. 注意事项

1. 永久图片素材新增后，将带有URL返回给开发者，开发者可以在腾讯系域名内使用（腾讯系域名外使用，图片将被屏蔽）。
2. 公众号的素材库保存总数量有上限：图文消息素材、图片素材上限为100000，其他类型为1000。
3. 素材的格式大小等要求与公众平台官网一致：
 - 图片（image）: 10M，支持bmp/png/jpeg/jpg/gif格式
 - 语音（voice）：2M，播放长度不超过60s，mp3/wma/wav/amr格式
 - 视频（video）：10MB，支持MP4格式
 - 缩略图（thumb）：64KB，支持JPG格式
4. 图文消息的具体内容中，微信后台将过滤外部的图片链接，图片url需通过[上传图文消息图片](api_uploadimage)接口上传图片获取。
5. [上传图文消息图片](api_uploadimage)接口所上传的图片，不占用公众号的素材库中图片数量的100000个的限制，图片仅支持jpg/png格式，大小必须在1MB以下。
6. 图文消息支持正文中插入自己账号和其他公众号/服务号已群发文章链接的能力。

## 5. 代码示例

### 5.1 新增视频示例

请求示例

``` bash
curl "https://api.weixin.qq.com/cgi-bin/material/add_material?access_token=ACCESS_TOKEN&type=TYPE" -F media=@media.file -F description='{"title":VIDEO_TITLE, "introduction":INTRODUCTION}'
```

返回示例

``` json
{
  "media_id": "MEDIA_ID_123456",
  "url": ""
}
```

### 5.2 新增图片示例

请求示例

``` json
curl "https://api.weixin.qq.com/cgi-bin/material/add_material?access_token=ACCESS_TOKEN&type=TYPE" -F media=@media.file
```

返回示例

``` json
{
  "media_id": "MEDIA_ID_654321",
  "url": "https://example.com/image.jpg"
}
```

## 6. 错误码

以下是本接口的错误码列表，其他错误码可参考 [通用错误码](/doc/oplatform/developers/errCode/README.md)；调用接口遇到报错，可使用官方提供的 [API 诊断工具](https://developers.weixin.qq.com/console/devtools/debug?utm_source=api_errcode) 辅助定位和分析问题。

```json
[
  {
    "错误码": "40007",
    "错误描述": "invalid media_id",
    "解决方案": "无效媒体ID"
  }
]
```

## 7. 适用范围

本接口在不同账号类型下的可调用情况：

```json
[
  {
    "公众号": "✔",
    "服务号": "✔"
  }
]
```

- ✔：该账号可调用此接口。
- 其他未明确声明的账号类型，如无特殊说明，均不可调用此接口。
