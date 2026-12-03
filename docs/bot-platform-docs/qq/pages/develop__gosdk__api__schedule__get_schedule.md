---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/schedule/get_schedule.html
title: 获取日程详情
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取日程详情

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/schedule/get_schedule.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

获取某个日程的详情。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | [子频道 ID](/wiki/develop/gosdk/model/channel.html) |
| scheduleId | 是 | string | 日程 ID |

## 返回说明

返回 [Schedule](#schedule) 对象。

### Schedule

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| ID | string | 日程 ID |
| Name | string | 日程名称 |
| Description | string | 日程描述 |
| StartTimestamp | string | 日程开始时间戳(**`ms`**) |
| EndTimestamp | string | 日程结束时间戳(**`ms`**) |
| Creator | [Member](#member) | 创建者 |
| JumpChannelID | string | 日程开始时跳转到的子频道 ID |
| RemindType | string | 日程提醒类型，取值参考[RemindType](#remindtype) |

### Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| User | [User](#user) | 用户的频道基础信息，只有成员相关接口中会填充此信息 |
| Nick | string | 用户在频道内的昵称 |
| JoinedAt | Timestamp | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |

### User

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| ID | string | 用户 ID |
| Username | string | 用户名 |
| Bot | boolean | 是否是机器人 |

### RemindType

| 提醒类型 id | 描述 |
| --- | --- |
| 0 | 不提醒 |
| 1 | 开始时提醒 |
| 2 | 开始前 5 分钟提醒 |
| 3 | 开始前 15 分钟提醒 |
| 4 | 开始前 30 分钟提醒 |
| 5 | 开始前 60 分钟提醒 |

## 返回示例

`data`：
