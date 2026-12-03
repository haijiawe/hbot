---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_join_approval_strategy.get.html
title: 查询入群自动审批策略列表
last_updated: 9/3/2026, 5:58:34 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 查询入群自动审批策略列表

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_join_approval_strategy.get.html
> 官方“上次更新”：9/3/2026, 5:58:34 PM

查询当前生效中的策略列表，按创建时间倒序，支持分页。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/join\_approval\_strategy |
| HTTP Method | GET |
| 接口频率限制 | 60 QPM |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| cursor | string | 否 | 分页游标，首次请求可不传或传空串 |
| limit | integer | 否 | 单页数量，默认 20，最大 50 |

### 请求示例

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| strategies | \[\][JoinApprovalStrategy](#schema-joinapprovalstrategy) | 生效中的策略列表 |
| next\_cursor | string | 下一页游标，空串表示已到末页 |

**JoinApprovalStrategy**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| strategy\_id | string | 策略 ID |
| group\_openids | \[\]string | 关联的群 openid 列表（创建时使用 group\_openids 时返回） |
| group\_ids | array | 关联的 QQ 群号列表（创建时使用 group\_ids 时返回） |
| whitelist\_user\_count | integer | 白名单中的号码数量（估算，可能存在少量误差） |
| is\_enable | string | 策略是否启用，on-启用 off-关闭 |
| expire\_at | string | 过期时间（RFC3339 格式） |
| created\_at | string | 创建时间（RFC3339 格式） |
| updated\_at | string | 最近更新时间（RFC3339 格式） |
| remark | string | 策略备注 |

## 响应示例
