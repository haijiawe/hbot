---
source: https://open.dingtalk.com/document/development/register-callback-events.md
title: "注册回调事件"
section: "服务端 API"
---

# 注册回调事件

调用本接口注册回调事件。  
**重要**

本接口后续将维持现有功能且不再新增能力，已接入用户不受影响。
如下图所示，钉钉服务器会向URL发起"**测试回调URL**"事件，来验证填写URL的合法性，URL服务器需要在接收到回调之后返回带有success的加密字符串，才能完成订阅。  
**重要**

一个应用只能注册一个接收回调的URL地址。

单击[这里](https://github.com/open-dingtalk/dingtalk-callback-Crypto)获取回调加解密类库和对应demo。

![事件订阅](https://help-static-aliyun-doc.aliyuncs.com/assets/img/zh-CN/4167497061/p200499.png)

## 权限

|  应用类型   | 是否支持调用 |    权限申请方式    | API Explorer调试 |
|---------|--------|--------------|----------------|
| 企业内部应用  | 是      | **说明** 不支持新增 | ---            |
| 第三方企业应用 | 是      | **说明** 不支持新增 | ---            |
| 第三方个人应用 | 否      | **说明** 不支持新增 | ---            |

## 基本信息

**请求方式**：POST

**请求地址**：\`https://oapi.dingtalk.com/call_back/register_call_back\`

## Query参数

|      名称      |   类型   | 是否必填 |   示例值    |                                                                                                                        描述                                                                                                                        |
|--------------|--------|------|----------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| access_token | String | 是    | 6d1bxxxx | 调用该接口的应用凭证。 * 企业内部应用可通过[获取企业内部应用的access_token](https://open.dingtalk.com/document/development/obtain-orgapp-token.md)接口获取。 * 第三方企业应用可通过[服务商获取第三方应用授权企业的access_token](https://open.dingtalk.com/document/development/obtain-isvapp-token.md)接口获取。 |

## Body参数

|      名称       |     类型     | 是否必填 |                           示例值                           |                                               描述                                                |
|---------------|------------|------|---------------------------------------------------------|-------------------------------------------------------------------------------------------------|
| call_back_tag | String\[\] | 是    | \["user_add_org", "user_modify_org", "user_leave_org"\] | 注册的事件类型。                                                                                        |
| token         | String     | 是    | dingtalk                                                | 加解密需要用到的token，可以随机填写，长度大于等于6个字符且少于64个字符。                                                        |
| aes_key       | String     | 是    | hvnzd2y8jkhx8yoo4483xxxx                                | 数据加密密钥。用于回调数据的加密，长度固定为43个字符，从a-z，A-Z，0-9共62个字符中选取，您可以随机生成，ISV(服务提供商)推荐使用注册套件时填写的EncodingAESKey。 |
| url           | String     | 是    | www.dingtalk.com                                        | 接收事件回调的url，必须是公网可以访问的url地址。                                                                     |

## 返回参数

|   名称    |   类型   | 示例值 |   描述   |
|---------|--------|-----|--------|
| errmsg  | String | ok  | 返回码描述。 |
| errcode | Number | 0   | 返回码。   |

## 示例

**请求示例（HTTP）**


```http
POST https://oapi.dingtalk.com/call_back/register_call_back?access_token=ACCESS_TOKEN
```



请求正文


```json
{
  "call_back_tag":["user_add_org", "user_modify_org", "user_leave_org"],
  "aes_key":"hvnzd2y8jkhx8yoo4483xxxx",
  "url":"www.dingtalk.com",
  "token":"dingtalk"
}
```



**请求示例（JAVA SDK）**


```java
DingTalkClient client = new DefaultDingTalkClient("https://oapi.dingtalk.com/call_back/register_call_back");
OapiCallBackRegisterCallBackRequest request = new OapiCallBackRegisterCallBackRequest();
request.setUrl("http://test001.vaiwan.com/eventreceive");
request.setAesKey("hvnzd2y8jkhx8yoo4483xxxx");
request.setToken("dingtalk");
 request.setCallBackTag(Arrays.asList("user_add_org", "user_modify_org", "user_leave_org"));
OapiCallBackRegisterCallBackResponse response = client.execute(request,accessToken);
```



**返回示例**


```json
{
  "errcode":0,
  "errmsg":"ok"
}
```
