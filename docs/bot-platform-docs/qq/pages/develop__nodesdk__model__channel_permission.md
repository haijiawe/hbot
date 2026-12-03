---
source: https://bot.q.qq.com/wiki/develop/nodesdk/model/channel_permission.html
title: 子频道权限对象(ChannelPermissions) v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 子频道权限对象(ChannelPermissions) v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/model/channel_permission.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

## ChannelPermissions

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | 子频道 ID |
| user\_id/role\_id | string | 用户 ID 或 身份组 ID |
| permissions | string | 用户拥有的子频道权限，具体值参考[permissions](#permissions) |

### Permissions

权限是 QQ 频道管理频道成员的一种方式，管理员可以对不同的人、不同的子频道设置特定的权限。用户的权限包括`个人权限`和`身份组权限`两部分，最终生效是取两种权限的并集。

权限在`服务端`使用`十六进制`方式描述，现有权限类型如下：

| 权限 | 值 | 描述 |
| --- | --- | --- |
| 可查看子频道 | 0x0000000001(1 << 0) | 支持`指定成员`可见类型，支持`身份组`可见类型 |
| 可管理子频道 | 0x0000000002(1 << 1) | 创建者、管理员、子频道管理员都具有此权限 |
| 可发言子频道 | 0x0000000004(1 << 2) | 支持`指定成员`发言类型，支持`身份组`发言类型 |

提示

对`位运算`和`移位操作符`不熟悉的可参考[相关文档 (opens new window)](https://developer.mozilla.org/zh-CN/docs/Web/JavaScript/Guide/Expressions_and_Operators#%E4%BD%8D%E8%BF%90%E7%AE%97%E7%AC%A6)。 以上述`可发言子频道`权限为例，操作数`1`经`1<<2`移位操作后，对应的二进制数为`100`，对应的`16`进制数为`0x4`。同理如果要表示权限`可发言 + 可查看`，将两种权限做加法即可，即：`0x0000000002`+`0x0000000004`\=`0x0000000006`。

`SDK`中权限用`十进制字符串`描述，例如字符串`'2'`表示拥有`可管理子频道`权限。
