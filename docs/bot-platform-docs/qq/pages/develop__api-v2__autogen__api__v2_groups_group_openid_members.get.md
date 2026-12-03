---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_members.get.html
title: 获取群成员列表
last_updated: 9/3/2026, 5:57:51 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取群成员列表

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_members.get.html
> 官方“上次更新”：9/3/2026, 5:57:51 PM

获取群成员列表，每次最多返回 30 条，支持分页。

该能力正在内邀接入中，敬请期待

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/{group\_openid}/members |
| HTTP Method | GET |
| 接口频率限制 | 60 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| group\_openid | string | 是 | 群OpenID |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| cursor | string | 否 | 分页游标，首次请求可不传或传空串；后续传上一次响应的 next\_cursor |

### 请求示例

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| members | \[\][Member](#schema-member) | 成员列表，每次最多返回 30 条 |
| next\_cursor | string | 下一页游标，空串表示已到末页 |

**Member**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| member\_openid | string | 成员 OpenID |
| username | string | 用户昵称 |
| member\_role | string | 群成员角色 member-普通成员，owner-群主，admin-管理员 |
| bot | boolean | 是否机器人 |
| joined\_at | string | 入群时间戳（RFC3339格式） |
| union\_openid | string | 用户在应用/开放平台下的统一标识（如有） |

## 响应示例

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 11253 | 应用无接口访问权限 | 该接口仅白名单机器人可用，请联系平台运营申请权限 |
