---
source: https://developers.weixin.qq.com/doc/subscription/api/custommenu/api_createcustommenu.md
title: "创建自定义菜单"
---

# 创建自定义菜单

[调试诊断](https://developers.weixin.qq.com/console/devtools/debug?utm_source=api_tools)

> 接口应在服务器端调用，不可在前端（小程序、网页、APP等）直接调用，具体可参考[接口调用指南](/doc/oplatform/developers/dev/guide.md)。

接口英文名：createCustomMenu

该接口用于创建公众号/服务号的自定义菜单。

## 1. 调用方式

### HTTPS 调用

```bash
POST https://api.weixin.qq.com/cgi-bin/menu/create?access_token=ACCESS_TOKEN
```

### 云调用

- 调用方法：officialAccount.menu.create

- 出入参和 HTTPS 调用相同，调用方式可查看 [云调用](/doc/oplatform/developers/dev/cloudCall.md) 说明文档。

### 第三方调用

- 本接口支持第三方平台代商家调用。

- 该接口所属的权限集 id 为：15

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
    "参数名": "button",
    "类型": "objarray",
    "必填": "是",
    "说明": "一级菜单结构体数组"
  }
]
```

">

### Body.button(Array) `Object Payload`

一级菜单结构体数组

```json
[
  {
    "参数名": "type",
    "类型": "string",
    "必填": "否",
    "示例": "click",
    "说明": "菜单的响应动作类型（与 sub_button 互斥）",
    "枚举": "枚举值"
  },
  {
    "参数名": "name",
    "类型": "string",
    "必填": "是",
    "示例": "今日歌曲",
    "说明": "菜单标题，不超过16个字节，子菜单不超过60个字节",
    "枚举": "-"
  },
  {
    "参数名": "key",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "菜单KEY值，用于消息接口推送，不超过128字节。click等点击类型必须。",
    "枚举": "-"
  },
  {
    "参数名": "url",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "网页链接，用户点击菜单可打开链接，不超过1024字节。 type为miniprogram时，不支持小程序的老版本客户端将打开本url。view、miniprogram类型必填。",
    "枚举": "-"
  },
  {
    "参数名": "media_id",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "调用新增永久素材接口返回的合法media_id。media_id类型和view_limited类型必须",
    "枚举": "-"
  },
  {
    "参数名": "appid",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "小程序的appid（仅认证的账号可配置），miniprogram类型必填；且注意 appid 是小写的",
    "枚举": "-"
  },
  {
    "参数名": "pagepath",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "小程序的页面路径，miniprogram类型必须",
    "枚举": "-"
  },
  {
    "参数名": "article_id",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "发布后获得的合法 article_id，article_id类型和article_view_limited类型必须",
    "枚举": "-"
  },
  {
    "参数名": "sub_button",
    "类型": "objarray",
    "必填": "否",
    "示例": "-",
    "说明": "二级菜单结构体数组",
    "枚举": "-"
  }
]
```

__sub_button">

### Body.button(Array).sub_button `Object Payload`

二级菜单结构体数组

```json
[
  {
    "参数名": "type",
    "类型": "string",
    "必填": "是",
    "示例": "click",
    "说明": "菜单的响应动作类型（同一级菜单的 type）"
  },
  {
    "参数名": "name",
    "类型": "string",
    "必填": "是",
    "示例": "今日歌曲",
    "说明": "菜单标题，不超过16个字节，子菜单不超过60个字节"
  },
  {
    "参数名": "key",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "菜单KEY值，用于消息接口推送，不超过128字节。click等点击类型必须。"
  },
  {
    "参数名": "url",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "网页链接，用户点击菜单可打开链接，不超过1024字节。 type为miniprogram时，不支持小程序的老版本客户端将打开本url。view、miniprogram类型必填。"
  },
  {
    "参数名": "media_id",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "调用新增永久素材接口返回的合法media_id。media_id类型和view_limited类型必须"
  },
  {
    "参数名": "appid",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "小程序的appid（仅认证公众号可配置），miniprogram类型必须"
  },
  {
    "参数名": "pagepath",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "小程序的页面路径，miniprogram类型必须"
  },
  {
    "参数名": "article_id",
    "类型": "string",
    "必填": "否",
    "示例": "-",
    "说明": "发布后获得的合法 article_id，article_id类型和article_view_limited类型必须"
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
    "说明": "错误描述"
  }
]
```

## 4. 枚举信息

__type">

### Body.button(Array).type `Enum`

菜单的响应动作类型（与 sub_button 互斥）

```json
[
  {
    "枚举值": "click",
    "描述": "click"
  },
  {
    "枚举值": "view",
    "描述": "view"
  },
  {
    "枚举值": "scancode_push",
    "描述": "scancode_push"
  },
  {
    "枚举值": "scancode_waitmsg",
    "描述": "scancode_waitmsg"
  },
  {
    "枚举值": "pic_sysphoto",
    "描述": "pic_sysphoto"
  },
  {
    "枚举值": "pic_photo_or_album",
    "描述": "pic_photo_or_album"
  },
  {
    "枚举值": "pic_weixin",
    "描述": "pic_weixin"
  },
  {
    "枚举值": "location_select",
    "描述": "location_select"
  },
  {
    "枚举值": "media_id",
    "描述": "media_id"
  },
  {
    "枚举值": "article_id",
    "描述": "article_id"
  },
  {
    "枚举值": "article_view_limited",
    "描述": "article_view_limited"
  },
  {
    "枚举值": "miniprogram",
    "描述": "miniprogram"
  }
]
```

## 5. 注意事项

1. 自定义菜单最多包括3个一级菜单，每个一级菜单最多包含5个二级菜单。
2. 一级菜单最多4个汉字，二级菜单最多8个汉字，多出来的部分将会以“...”代替。
3. 创建自定义菜单后，菜单的刷新策略是，在用户进入公众号/服务号会话页或公众号/服务号profile页时，如果发现上一次拉取菜单的请求在5分钟以前，就会拉取一下菜单，如果菜单有更新，就会刷新客户端的菜单。测试时可以尝试取消关注公众号/服务号后再次关注，则可以看到创建后的效果。​

自定义菜单接口可实现多种类型按钮，如下：
1. click：点击推事件用户点击click类型按钮后，微信服务器会通过消息接口推送消息类型为event的结构给开发者（参考消息接口指南），并且带上按钮中开发者填写的key值，开发者可以通过自定义的key值与用户进行交互；
2. view：跳转URL用户点击view类型按钮后，微信客户端将会打开开发者在按钮中填写的网页URL，可与网页授权获取用户基本信息接口结合，获得用户基本信息。
3. scancode_push：扫码推事件用户点击按钮后，微信客户端将调起扫一扫工具，完成扫码操作后显示扫描结果（如果是URL，将进入URL），且会将扫码的结果传给开发者，开发者可以下发消息。
4. scancode_waitmsg：扫码推事件且弹出“消息接收中”提示框用户点击按钮后，微信客户端将调起扫一扫工具，完成扫码操作后，将扫码的结果传给开发者，同时收起扫一扫工具，然后弹出“消息接收中”提示框，随后可能会收到开发者下发的消息。
5. pic_sysphoto：弹出系统拍照发图用户点击按钮后，微信客户端将调起系统相机，完成拍照操作后，会将拍摄的相片发送给开发者，并推送事件给开发者，同时收起系统相机，随后可能会收到开发者下发的消息。
6. pic_photo_or_album：弹出拍照或者相册发图用户点击按钮后，微信客户端将弹出选择器供用户选择“拍照”或者“从手机相册选择”。用户选择后即走其他两种流程。
7. pic_weixin：弹出微信相册发图器用户点击按钮后，微信客户端将调起微信相册，完成选择操作后，将选择的相片发送给开发者的服务器，并推送事件给开发者，同时收起相册，随后可能会收到开发者下发的消息。
8. location_select：弹出地理位置选择器用户点击按钮后，微信客户端将调起地理位置选择工具，完成选择操作后，将选择的地理位置发送给开发者的服务器，同时收起位置选择工具，随后可能会收到开发者下发的消息。
9. media_id：下发消息（除文本消息）用户点击media_id类型按钮后，微信服务器会将开发者填写的永久素材id对应的素材下发给用户，永久素材类型可以是图片、音频、视频。请注意：永久素材id必须是在“素材管理/新增永久素材”接口上传后获得的合法id。
10. article_id：用户点击 article_id 类型按钮后，微信客户端将会以卡片形式，下发开发者在按钮中填写的图文消息
11. article_view_limited：类似 view_limited，但不使用 media_id 而使用 article_id

注意: 草稿接口灰度完成后，将不再支持图文信息类型的 media_id 和 view_limited，有需要的，请使用 article_id 和 article_view_limited 代替

**请注意，3到8的所有事件，仅支持微信iPhone5.4.1以上版本，和Android5.4以上版本的微信用户，旧版本微信用户点击后将没有回应，开发者也不能正常接收到事件推送。9-11，是专门给第三方平台旗下未微信认证（具体而言，是资质认证未通过）的公众号准备的事件类型，它们是没有事件推送的，能力相对受限，其他类型的公众号/服务号不必使用。**

## 6. 代码示例

### 6.1 click和view

请求示例

```json
 {
     "button":[
     {
          "type":"click",
          "name":"今日歌曲",
          "key":"V1001_TODAY_MUSIC"
      },
      {
           "name":"菜单",
           "sub_button":[
           {
               "type":"view",
               "name":"搜索",
               "url":"http://www.soso.com/"
            },
            {
                 "type":"miniprogram",
                 "name":"wxa",
                 "url":"http://mp.weixin.qq.com",
                 "appid":"wx286b93c14bbf93aa",
                 "pagepath":"pages/lunar/index"
             },
            {
               "type":"click",
               "name":"赞一下我们",
               "key":"V1001_GOOD"
            }]
       }]
 }
```

返回示例

``` json
{
  "errcode": 0,
  "errmsg": "ok"
}
```

### 6.2 其他新增按钮类型

请求示例

```json
{
    "button": [
        {
            "name": "扫码",
            "sub_button": [
                {
                    "type": "scancode_waitmsg",
                    "name": "扫码带提示",
                    "key": "rselfmenu_0_0",
                    "sub_button": [ ]
                },
                {
                    "type": "scancode_push",
                    "name": "扫码推事件",
                    "key": "rselfmenu_0_1",
                    "sub_button": [ ]
                }
            ]
        },
        {
            "name": "发图",
            "sub_button": [
                {
                    "type": "pic_sysphoto",
                    "name": "系统拍照发图",
                    "key": "rselfmenu_1_0",
                   "sub_button": [ ]
                 },
                {
                    "type": "pic_photo_or_album",
                    "name": "拍照或者相册发图",
                    "key": "rselfmenu_1_1",
                    "sub_button": [ ]
                },
                {
                    "type": "pic_weixin",
                    "name": "微信相册发图",
                    "key": "rselfmenu_1_2",
                    "sub_button": [ ]
                }
            ]
        },
        {
            "name": "发送位置",
            "type": "location_select",
            "key": "rselfmenu_2_0"
        },
        {
           "type": "media_id",
           "name": "图片",
           "media_id": "MEDIA_ID1"
        },
        {
           "type": "view_limited",
           "name": "图文消息",
           "media_id": "MEDIA_ID2"
        },
        {
            "type": "article_id",
            "name": "发布后的图文消息",
            "article_id": "ARTICLE_ID1"
        },
        {
            "type": "article_view_limited",
            "name": "发布后的图文消息",
            "article_id": "ARTICLE_ID2"
        }
    ]
}
```

返回示例

``` json
{
  "errcode": 0,
  "errmsg": "ok"
}
```

## 7. 错误码

以下是本接口的错误码列表，其他错误码可参考 [通用错误码](/doc/oplatform/developers/errCode/README.md)；调用接口遇到报错，可使用官方提供的 [API 诊断工具](https://developers.weixin.qq.com/console/devtools/debug?utm_source=api_errcode) 辅助定位和分析问题。

```json
[
  {
    "错误码": "0",
    "错误描述": "ok或者in a normal state",
    "解决方案": "ok是指从不正常变成正常 in a normal state是指本来就正常"
  },
  {
    "错误码": "40018",
    "错误描述": "invalid button name size",
    "解决方案": "不合法的按钮名字长度"
  }
]
```

## 8. 适用范围

本接口在不同账号类型下的可调用情况：

```json
[
  {
    "公众号": "仅认证",
    "服务号": "✔"
  }
]
```

- 仅认证：表示仅允许企业主体已认证账号调用，未认证或不支持认证的账号无法调用。
- ✔：该账号可调用此接口。
- 其他未明确声明的账号类型，如无特殊说明，均不可调用此接口。

![](https://res8.wxqcloud.qq.com.cn/wxdoc/56617deb-b17d-4cf1-bccd-71d2c41ccc76.svg)接口变更日志（1条）
2025 年 11 月 25 日更新  `appid`  字段描述
