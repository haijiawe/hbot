---
source: https://bot.q.qq.com/wiki/develop/nodesdk/member/delete_member.html
title: 删除频道成员 v1.0.0
last_updated: 1/20/2022, 10:45:14 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除频道成员 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/member/delete_member.html
> 官方“上次更新”：1/20/2022, 10:45:14 AM

移除频道的某个成员。

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

## 使用示例

注意

-   需要使用的 token 对应的用户具备踢人权限。如果是机器人，要求被添加为管理员。
-   操作成功后，会触发频道成员删除事件

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |
| userId | 是 | string | 用户 ID |

## 返回说明

返回结果为空。

## 返回示例

`data`:
