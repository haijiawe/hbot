---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/forum/put_thread.html
title: 发表帖子
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发表帖子

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/forum/put_thread.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

-   创建成功后，返回创建成功的任务ID。

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| title | string | 帖子标题 |
| content | string | 帖子内容 |
| format | uint32 | [帖子文本格式](#Format) |

### Format

-   帖子文本格式

| 字段名 | 值 | 描述 |
| --- | --- | --- |
| FORMAT\_TEXT | 1 | 普通文本 |
| FORMAT\_HTML | 2 | HTML |
| FORMAT\_MARKDOWN | 3 | Markdown |
| FORMAT\_JSON | 4 | JSON（content参数可参照[RichText](/wiki/develop/api-v2/server-inter/channel/content/forum/model.html#RichText)结构） |

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 返回

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| task\_id | string | 帖子任务ID |
| create\_time | string | 发帖时间戳，单位：秒 |

## 示例

请求数据包

响应数据包
