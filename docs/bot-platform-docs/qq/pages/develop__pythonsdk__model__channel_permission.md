---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/model/channel_permission.html
title: 子频道权限对象(ChannelPermissions)
last_updated: 5/17/2022, 9:48:09 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 子频道权限对象(ChannelPermissions)

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/model/channel_permission.html
> 官方“上次更新”：5/17/2022, 9:48:09 PM

### ChannelPermissions

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | 子频道 ID |
| user\_id | string | 用户 ID |
| permissions | string | 用户拥有的子频道权限，具体值参考[permissions](#permissions) |

### Permissions

权限是 QQ 频道管理频道成员的一种方式，管理员可以对不同的人、不同的子频道设置特定的权限。用户的权限包括**个人权限**和**身份组权限**两部分，最终生效是取两种权限的并集。

*注意：不能设置ID为1的身份组权限。逻辑上未获得任何身份组权限的普通用户被归到"普通用户"身份组（ID=1）。*

权限使用位图表示，传递时序列化为十进制数值字符串。如权限值为`0x6FFF`，会被序列化为十进制`"28671"`。

| 权限 | 值 | 描述 |
| --- | --- | --- |
| 可查看子频道 | 0x0000000001 (1 << 0) | 目前仅支持`指定成员`可见类型，不支持`身份组`可见类型 |
| 可管理子频道 | 0x0000000002 (1 << 1) | 创建者、管理员、子频道管理员都具有此权限 |
| 可发言子频道 | 0x0000000004 (1 << 2) | 支持`指定成员`发言类型，支持`身份组`发言类型 |
| 可直播子频道 | 0x0000000004 (1 << 3) | 支持`指定成员`发起直播，支持`身份组`发起直播；仅可在直播子频道中设置 |

##### 参数参考

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| add | string | 字符串形式的位图表示赋予用户的权限 |
| remove | string | 字符串形式的位图表示删除用户的权限 |
