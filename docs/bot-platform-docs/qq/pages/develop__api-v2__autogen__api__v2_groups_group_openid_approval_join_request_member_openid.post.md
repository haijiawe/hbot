---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_approval_join_request_member_openid.post.html
title: 入群申请审批
last_updated: 8/11/2026, 12:53:33 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 入群申请审批

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_approval_join_request_member_openid.post.html
> 官方“上次更新”：8/11/2026, 12:53:33 PM

审批入群申请：approve 通过，decline 拒绝。

机器人需拥有群管理员身份。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/{group\_openid}/approval\_join\_request/{member\_openid} |
| HTTP Method | POST |
| 接口频率限制 | 60 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| group\_openid | string | 是 | 群OpenID |
| member\_openid | string | 是 | 成员OpenID |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| op | string | 是 | 审批动作：approve 通过，decline 拒绝 |
| join\_request\_id | string | 否 | 申请ID |
| reject\_reason | string | 否 | 拒绝理由，op=decline 时可填 |
| add\_to\_member\_blacklist | boolean | 否 | 是否同时加入群黑名单，默认 false, action=decline 时可填 |

### 请求示例

**通过用户审批**

**拒绝并拉黑**

## 响应

无

## 响应示例
