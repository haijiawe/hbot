---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/patch_guild_role.html
title: 修改频道身份组
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 修改频道身份组

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/patch_guild_role.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于修改频道 `guild_id` 下 `role_id` 指定的身份组。

-   需要使用的 `token` 对应的用户具备修改身份组权限。如果是机器人，要求被添加为管理员。
-   接口会修改传入的字段，不传入的默认不会修改，至少要传入一个参数。

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| name | string | 名称(非必填) |
| color | uint32 | ARGB 的 HEX 十六进制颜色值转换后的十进制数值(非必填) |
| hoist | int32 | 在成员列表中单独展示: 0-否, 1-是(非必填) |

## 返回

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| role\_id | string | 身份组 ID |
| role | [Role](/wiki/develop/api-v2/server-inter/channel/role/member/role_model.html#role) 对象 | 修改后的频道身份组对象 |

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
