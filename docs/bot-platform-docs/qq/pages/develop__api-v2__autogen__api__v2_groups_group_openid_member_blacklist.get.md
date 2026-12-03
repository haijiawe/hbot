---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_member_blacklist.get.html
title: 群黑名单查询
last_updated: 9/3/2026, 5:58:29 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 群黑名单查询

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_member_blacklist.get.html
> 官方“上次更新”：9/3/2026, 5:58:29 PM

查询群黑名单列表，支持分页。

该能力正在内邀接入中，敬请期待

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/{group\_openid}/member\_blacklist |
| HTTP Method | GET |
| 接口频率限制 | 30 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| group\_openid | string | 是 | 群OpenID |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| cursor | string | 否 | 分页游标，首次请求可不传或传空串 |
| limit | integer | 否 | 单页数量，默认 20，最大 100 |

### 请求示例

**群黑名单查询**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| users | \[\][BlacklistUser](#schema-blacklistuser) | 黑名单用户列表 |
| next\_cursor | string | 下一页游标，空串表示已到末页 |

**BlacklistUser**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| union\_openid | string | 用户在应用/开放平台下的统一标识（如有） |
| member\_openid | string | 用户 openid |
| username | string | 用户昵称 |
| banned\_at | string | 拉黑时间戳（RFC3339 格式） |
| bot | boolean | 是否为机器人账号 |

## 响应示例

**获取群黑名单列表成功**

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 11253 | 应用无接口访问权限 | 该接口仅白名单机器人可用，请联系平台运营申请权限 |
