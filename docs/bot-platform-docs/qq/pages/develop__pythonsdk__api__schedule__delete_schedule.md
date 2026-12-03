---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/schedule/delete_schedule.html
title: 删除日程
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除日程

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/schedule/delete_schedule.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

删除`日程子频道`里的一个日程。

注意

要求操作人具有管理频道的权限，如果是机器人，则需要将机器人设置为管理员。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | [子频道 ID](/wiki/develop/pythonsdk/model/channel.html) |
| schedule\_id | 是 | string | 日程 ID |

## 返回说明

返回结果为空。

## 返回示例

`data`：
