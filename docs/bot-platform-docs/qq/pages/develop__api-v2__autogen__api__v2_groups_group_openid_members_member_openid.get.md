---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_members_member_openid.get.html
title: 获取群成员信息
last_updated: 11/27/2026, 3:46:41 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取群成员信息

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_members_member_openid.get.html
> 官方“上次更新”：11/27/2026, 3:46:41 PM

获取指定群成员的详细信息。

该能力正在内邀接入中，敬请期待

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/{group\_openid}/members/{member\_openid} |
| HTTP Method | GET |
| 接口频率限制 | 30 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| group\_openid | string | 是 | 群OpenID |
| member\_openid | string | 是 | 成员OpenID |

### 请求示例

**获取群成员信息**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| member\_openid | string | 成员 OpenID |
| username | string | 用户昵称 |
| member\_role | string | 群成员角色 member-普通成员，owner-群主，admin-管理员 |
| bot | boolean | 是否机器人 |
| joined\_at | string | 入群时间戳（RFC3339格式） |
| union\_openid | string | 用户在应用/开放平台下的统一标识（如有） |

## 响应示例

**获取群成员信息**

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 40103002 | 请求错误 | 检查请求 |
| 40011028 | 请求的资源不存在(用户/群已注销) | 群已经解散 |
| 11253 | 应用无接口访问权限 | 该接口仅白名单机器人可用，请联系平台运营申请权限 |
