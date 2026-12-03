---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/channel/delete_channel.html
title: 删除子频道
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除子频道

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/channel/delete_channel.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

移除一个子频道。

## 使用示例

注意

-   要求操作人具有`管理频道`的权限，如果是机器人，则需要将机器人设置为管理员。
-   创建成功后，返回创建成功的子频道对象，同时会触发一个频道创建的事件通知。
-   子频道的删除是无法撤回的，一旦删除，将无法恢复。

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | 子频道 ID |
