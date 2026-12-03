---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_batch_remove_members.post.html
title: 群成员批量移除
last_updated: 11/16/2026, 7:50:16 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 群成员批量移除

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_batch_remove_members.post.html
> 官方“上次更新”：11/16/2026, 7:50:16 PM

批量移除群成员，单次最多 20 个openid。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/{group\_openid}/batch\_remove\_members |
| HTTP Method | POST |
| 接口频率限制 | 30 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| group\_openid | string | 是 | 群OpenID |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| member\_openids | \[\]string | 是 | 需要移除的成员 member\_openid 列表，单次最多 20 个 |

### 请求示例

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| remove\_members\_result | string | 成功时返回 success |

## 响应示例

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 40103012 | 操作失败, 群主已经关闭操作权限 | 需要群主给机器人打开“移除群成员”权限开关。 |
| 40103011 | 操作失败, 机器人已经关闭操作权限 | 需要到WEB管理端给机器人打开"移除群成员"开关。 |
