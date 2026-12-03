---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/member/delete_guild_member.html
title: 删除频道成员
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除频道成员

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/member/delete_guild_member.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

移除频道的某个成员。

## 使用示例

注意

-   需要使用的 token 对应的用户具备踢人权限。如果是机器人，要求被添加为管理员。
-   操作成功后，会触发频道成员删除事件

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |
| userId | 是 | string | 用户 ID |
| MemberDeleteOption | 否 | [MemberDeleteOption](#MemberDeleteOption) | 删除用户的选项 |

## MemberDeleteOption

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| AddBlackList | 否 | bool | 删除成员的同时，将该用户添加到频道黑名单中 |
| DeleteHistoryMsgDays | 否 | int | 删除成员的同时，撤回该成员的消息，可以指定撤回消息的时间范围 |

> 注：消息撤回时间范围仅支持固定的天数：3，7，15，30。 特殊的时间范围：-1: 撤回全部消息。默认值为0不撤回任何消息
