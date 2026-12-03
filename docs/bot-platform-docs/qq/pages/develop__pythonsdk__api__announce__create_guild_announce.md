---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/announce/create_guild_announce.html
title: 创建频道公告推荐子频道
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建频道公告推荐子频道

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/announce/create_guild_announce.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

用于将指定子频道设置为当前频道的推荐子频道，并以全局公告形式展示。

注意

-   只有子频道权限为全体成员可见才可设置为推荐子频道。
-   **删除频道公告**推荐子频道请使用 [删除频道公告](/wiki/develop/pythonsdk/api/announce/delete_channel_announce.html),并将 `messageId` 设置为 `all`。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guild\_id | 是 | string | 频道 ID |
| channel\_id | 是 | string | 子频道 ID |
| message\_id | string | 消息 ID |  |

## 返回示例

`data`：
