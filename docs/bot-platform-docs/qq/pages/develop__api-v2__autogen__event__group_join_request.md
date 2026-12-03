---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_join_request.html
title: 用户申请加群事件
last_updated: 9/3/2026, 5:58:35 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 用户申请加群事件

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_join_request.html
> 官方“上次更新”：9/3/2026, 5:58:35 PM

用户申请加群请求触发此事件

1.只有当机器人是群管理员时才可以收到此事件。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | GROUP\_JOIN\_REQUEST |
| Intent | GROUP\_MEMBER\_EVENT (1<<24) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| group\_openid | string | 群OpenID |
| join\_request\_id | string | 申请ID,需要在申请接口回传 |
| risk\_tips | string | 安全提示语；可疑消息直接返回 warning\_tips；普通消息命中 sec\_risk\_rules 时返回 top\_tips |
| union\_openid | string | 用户在应用/开放平台下的统一标识（如有） |
| member\_openid | string | 申请人 openid |
| username | string | 申请人昵称 |
| apply\_at | string | 申请时间戳（RFC3339 格式） |
| apply\_source | string | 申请来源：self\_apply 主动申请，invited 被邀请 |
| invited\_by | string | 邀请人 openid（apply\_source=invited 时有效） |
| bot | boolean | 是否为机器人账号 |
| verify\_info | [VerifyInfo](#schema-verifyinfo) | 用户入群验证方式 |
| auto\_approved | [AutoAppproved](#schema-autoappproved) | 自动审批通过的扩展信息, 只有在下行事件中会携带。 |

**VerifyInfo**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| method | string | 入群验证方式：verify\_message / admin\_review\_qa |
| verify\_message | string | 验证消息内容；仅 auth\_type=verify\_message 时可能携带 |
| review\_qa\_list | \[\][ReviewQA](#schema-reviewqa) | 问答列表；仅 auth\_type=admin\_review\_qa 时可能携带 |

**ReviewQA**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| question | string | 管理员设置的问题 |
| answer | string | 申请人填写的答案 |

**AutoAppproved**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| strategy\_id | string | 自动审批通过的策略ID |

### 事件示例

**用户申请入群申请**

**其他用户邀请用户入群**

**用户入群申请自动申请通过**
