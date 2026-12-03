---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/forum/forum.html
title: 论坛事件对象(ForumEvent)
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 论坛事件对象(ForumEvent)

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/forum/forum.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## FORUM\_EVENT（intents FORUM\_EVENT）

## 发送时机

-   用户在话题子频道内发帖、评论、回复评论时产生该事件

## 主题事件

-   FORUM\_THREAD\_CREATE
-   FORUM\_THREAD\_UPDATE
-   FORUM\_THREAD\_DELETE

事件内容为 [Thread](/wiki/develop/api-v2/server-inter/channel/content/forum/model.html#Thread) 对象

## 示例

## 帖子事件

-   FORUM\_POST\_CREATE
-   FORUM\_POST\_DELETE

事件内容为 [Post](/wiki/develop/api-v2/server-inter/channel/content/forum/model.html#Post) 对象

## 示例

## 回复事件

-   FORUM\_REPLY\_CREATE
-   FORUM\_REPLY\_DELETE

事件内容为 [Reply](/wiki/develop/api-v2/server-inter/channel/content/forum/model.html#Reply) 对象

## 示例

## 帖子审核事件

-   FORUM\_PUBLISH\_AUDIT\_RESULT

事件内容为 [AuditResult](/wiki/develop/api-v2/server-inter/channel/content/forum/model.html#AuditResult) 对象
