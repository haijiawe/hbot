---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/channel/delete_channel.html
title: 删除子频道
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除子频道

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/channel/delete_channel.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

移除一个子频道。

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

## 使用示例

注意

-   要求操作人具有`管理频道`的权限，如果是机器人，则需要将机器人设置为管理员。
-   创建成功后，返回创建成功的子频道对象，同时会触发一个频道创建的事件通知。
-   子频道的删除是无法撤回的，一旦删除，将无法恢复。

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | 子频道 ID |

## 返回说明

成功返回 HTTP 状态码 200

## 返回示例

`data`：
