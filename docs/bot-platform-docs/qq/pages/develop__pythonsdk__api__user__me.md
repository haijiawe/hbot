---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/user/me.html
title: 获取当前用户信息
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取当前用户信息

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/user/me.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

## 使用示例

## 返回说明

使用当前用户信息填充的 [User](#user) 对象

### User

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户 ID |
| username | string | 用户名 |
| avatar | string | 用户头像地址 |
| union\_openid | string | 特殊关联应用的 openid，需要特殊申请并配置后才会返回。如需申请，请联系平台运营人员。 |
| union\_user\_account | string | 机器人关联的互联应用的用户信息，与 union\_openid 关联的应用是同一个。如需申请，请联系平台运营人员。 |

## 返回示例

`data`：
