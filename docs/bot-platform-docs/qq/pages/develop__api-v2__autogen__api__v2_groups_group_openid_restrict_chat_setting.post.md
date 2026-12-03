---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_restrict_chat_setting.post.html
title: 设置群成员禁言
last_updated: 9/3/2026, 5:58:33 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 设置群成员禁言

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_restrict_chat_setting.post.html
> 官方“上次更新”：9/3/2026, 5:58:33 PM

设置群成员级禁言。

机器人需拥有群管理员身份，最大禁言时长为 30 天。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/{group\_openid}/restrict\_chat\_setting |
| HTTP Method | POST |
| 接口频率限制 | 60 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| group\_openid | string | 是 | 群OpenID |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| members | \[\][SetMemberMuteState](#schema-setmembermutestate) | 否 | 用户禁言列表；每项通过 op 控制增/改/删， 单次设置不能超过 20 个 |

**SetMemberMuteState**

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| op | string | 是 | 操作类型：add 增加禁言，update 更新禁言到期时间，del 解除禁言 |
| member\_openid | string | 是 | 注意：增加/更新时，只能操作普通成员，不能操作群主，管理员，机器人 被禁言成员的 openid |
| mute\_expire\_at | string | 否 | 禁言到期时间（RFC3339 格式）；op=del 时可传空串表示立即解除禁言 |

### 请求示例

\*\*禁言指定用户 \*\*

## 响应

无

## 响应示例
