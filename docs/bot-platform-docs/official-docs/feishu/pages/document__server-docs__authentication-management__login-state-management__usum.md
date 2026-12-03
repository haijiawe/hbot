---
source: https://open.feishu.cn/document/server-docs/authentication-management/login-state-management/usum.md
title: "资源介绍"
section: "认证与授权"
---

#  资源介绍
##  资源定义
用于标识当前飞书用户的身份、设备及登录状态。

##  字段说明

名称 | 类型 | 描述
---|---|---
Authorization | string | `tenant_access_token`<br>**值格式**："Bearer `access_token`"<br>**示例值**："Bearer t-7f1bcd13fc57d46bac21793a18e560"<br>[了解更多：如何选择与获取 access token](https://open.feishu.cn/document/uAjLw4CM/ugTN1YjL4UTN24CO1UjN/trouble-shooting/how-to-choose-which-type-of-token-to-use)
Content-Type | string | **固定值**："application/json; charset=utf-8"
user_id_type | string | 用户 ID 类型<br>**示例值**："open_id"<br>**可选值有**：<br>- `open_id`：用户的 open id<br>- `union_id`：用户的 union id<br>- `user_id`：用户的 user id<br>**默认值**：`open_id`<br>**当值为 `user_id`，字段权限要求**：<br>获取用户 user ID(contact:user.employee_id:readonly)
user_ids | string | 用户ID​<br>​**示例值**：["47f621ff"]<br>**数据校验规则**：<br>最大长度：`100`
code | int | 错误码，非 0 表示失败​
msg | string | 错误描述​
data | \- | \-`
&emsp;∟&nbsp;mask_sessions | mask_session\[\] | 用户登录信息​
&emsp;&emsp;∟&nbsp;create_time | string | 创建时间​
&emsp;&emsp;∟&nbsp;terminal_type | int | 客户端类型<br>**可选值有**：<br>- `0`：未知<br>- `1`：个人电脑<br>- `2`：浏览器<br>- `3`：安卓手机<br>- `4`：Apple手机<br>- `5`：服务端
&emsp;&emsp;∟&nbsp;user_id | string | 用户ID​
##  数据示例​<br>```json<br>{​<br>"code": 0,​<br>"data": {​<br>"mask_sessions": [​<br>{​<br>"create_time": "1644980493",​<br>"terminal_type": 2,​<br>"user_id": "47f183f1f1"​<br>},​<br>{​<br>"create_time": "1644983127",​<br>"terminal_type": 2,​<br>"user_id": "47f183ff1"​<br>},​<br>{​<br>"create_time": "1644983127",​<br>"terminal_type": 2,​<br>"user_id": "47f183ff2"​<br>}​<br>]​<br>},​<br>"msg": ""​<br>}<br>```
