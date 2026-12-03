---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/guilds_guild_id_channels.post.html
title: 创建子频道
last_updated: 7/22/2026, 6:23:09 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建子频道

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/guilds_guild_id_channels.post.html
> 官方“上次更新”：7/22/2026, 6:23:09 PM

在指定频道下创建子频道。需要管理员权限。

需要管理员权限。私域接口，创建成功后会触发 CHANNEL\_CREATE 事件。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /guilds/{guild\_id}/channels |
| HTTP Method | POST |
| 接口频率限制 | 50 QPS |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| guild\_id | string | 是 |  |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| name | string | 否 | 子频道名称 |
| type | integer | 否 | 子频道类型 |
| sub\_type | integer | 否 | 子频道子类型 |
| position | integer | 否 | 排序值（分组类型必须 >= 2） |
| parent\_id | string | 否 | 所属分组 ID |
| private\_type | integer | 否 | 私密类型 |
| private\_user\_ids | \[\]string | 否 | 私密成员 ID 列表 |
| speak\_permission | integer | 否 | 发言权限 |
| application\_id | string | 否 | 应用子频道 AppID |

### 请求示例

**创建文字子频道**

**创建语音子频道**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 子频道 ID |
| guild\_id | string | 所属频道 ID |
| name | string | 子频道名 |
| type | integer | 子频道类型: 0=文字, 2=语音, 4=分组, 10005=直播, 10006=应用, 10007=论坛 |
| sub\_type | integer | 子频道子类型（文字子频道）: 0=闲聊, 1=公告, 2=攻略, 3=开黑 |
| position | integer | 排序值，从 1 开始 |
| parent\_id | string | 所属分组 ID（仅子频道有效） |
| owner\_id | string | 创建人 ID |
| private\_type | integer | 子频道私密类型: 0=公开, 1=群主管理员可见, 2=群主管理员+指定成员 |
| speak\_permission | integer | 子频道发言权限: 0=无效, 1=所有人, 2=群主管理员+指定成员 |
| application\_id | string | 应用子频道标识 |
| permissions | string | 用户拥有的子频道权限 |

## 响应示例

**示例1**
