---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_join_approval_strategy_strategy_id_whitelist_users.post.html
title: 修改入群自动审批策略的白名单号码
last_updated: 8/10/2026, 12:16:46 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 修改入群自动审批策略的白名单号码

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_join_approval_strategy_strategy_id_whitelist_users.post.html
> 官方“上次更新”：8/10/2026, 12:16:46 PM

对指定策略批量新增或删除白名单 QQ 号码，单次最多 10000 个，号码上限 10W。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/join\_approval\_strategy/{strategy\_id}/whitelist\_users |
| HTTP Method | POST |
| 接口频率限制 | 60 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| strategy\_id | string | 是 | 策略 ID |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| op | string | 是 | 操作类型：add 新增号码，del 删除号码 |
| whitelist\_users | \[\]string | 是 | QQ 号码列表，单次最多 10000 个；使用字符串类型避免 JS 精度问题 |

### 请求示例

**添加白名单**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| strategy\_id | string | 策略 ID |
| whitelist\_user\_count | integer | 操作后策略当前白名单号码数（估算） |
| updated\_at | string | 策略更新时间（RFC3339 格式） |

## 响应示例
