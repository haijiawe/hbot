---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/channel_update.html
title: 子频道更新
last_updated: 7/21/2026, 3:25:45 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 子频道更新

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/channel_update.html
> 官方“上次更新”：7/21/2026, 3:25:45 AM

子频道信息变更时触发。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | CHANNEL\_UPDATE |
| Intent | GUILDS (1<<0) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 子频道 ID |
| guild\_id | string | 所属频道 ID |
| name | string | 子频道名称 |
| type | integer | 子频道类型。0=文字, 2=语音, 4=分组, 10005=直播, 10006=应用, 10007=论坛 |
| sub\_type | integer | 子频道子类型 |
| owner\_id | string | 创建者 ID |
| op\_user\_id | string | 操作人 ID |

### 事件示例

**示例1**
