---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/guild_member.html
title: 频道成员事件
last_updated: 7/22/2024, 10:40:23 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 频道成员事件

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/guild_member.html
> 官方“上次更新”：7/22/2024, 10:40:23 AM

## 内容

在 [MemberWithGuildID](/wiki/develop/api-v2/server-inter/channel/role/member/model.html#MemberWithGuildID) 基础上，增加 `op_user_id` 代表操作人。

注：此事件由于开发较早，尚有一些字段未标准化处理，如 `joined_at`, `roles` 请开发者适配的时候注意。晚些时候我们也会将这些字段标准化处理。

## GUILD\_MEMBER\_ADD

### 发送时机

-   新用户加入频道

### 示例

## GUILD\_MEMBER\_UPDATE

### 发送时机

-   用户的频道属性发生变化，如频道昵称，或者身份组

### 示例

## GUILD\_MEMBER\_REMOVE

### 发送时机

-   用户离开频道

### 示例
