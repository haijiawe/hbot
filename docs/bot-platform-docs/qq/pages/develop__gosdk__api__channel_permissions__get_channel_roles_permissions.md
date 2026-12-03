---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/channel_permissions/get_channel_roles_permissions.html
title: 获取子频道身份组权限
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取子频道身份组权限

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/channel_permissions/get_channel_roles_permissions.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

获取指定子频道身份组的权限。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | 子频道 ID |
| roleId | 是 | string | 身份组 ID |

## 返回说明

返回 [ChannelRolesPermissions](#ChannelRolesPermissions) 对象。

### ChannelRolesPermissions

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| ChannelID | string | 子频道 ID |
| RoleID | string | 身份组 ID |
| Permissions | [permissions](#permissions) | 用户拥有的子频道权限，是个 string |

### Permissions

权限是 QQ 频道管理频道成员的一种方式，管理员可以对不同的人、不同的子频道设置特定的权限。用户的权限包括**个人权限**和**身份组权限**两部分，最终生效是取两种权限的并集。

权限使用位图表示，传递时序列化为十进制数值字符串。如权限值为`0x6FFF`，会被序列化为十进制`"28671"`。

| 权限 | 值 | 描述 |
| --- | --- | --- |
| 可查看子频道 | 0x0000000001 (1 << 0) | 目前仅支持`指定成员`可见类型，不支持`身份组`可见类型 |
| 可管理子频道 | 0x0000000002 (1 << 1) | 创建者、管理员、子频道管理员都具有此权限 |
| 可发言子频道 | 0x0000000004(1 << 2) | 支持`指定成员`发言类型，支持`身份组`发言类型 |

## 返回示例

`data`：
