---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_info.get.html
title: 获取群基本信息
last_updated: 11/16/2026, 5:01:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取群基本信息

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_groups_group_openid_info.get.html
> 官方“上次更新”：11/16/2026, 5:01:18 PM

获取指定群的基本信息。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/groups/{group\_openid}/info |
| HTTP Method | GET |
| 接口频率限制 | 30 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| group\_openid | string | 是 | 群OpenID |

### 请求示例

**获取群信息**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| group\_openid | string | 群 OpenID |
| group\_name | string | 群名称 |
| group\_finger\_memo | string | 群简介 |
| group\_class\_text | string | 群分类 |
| group\_tags | \[\]string | 群标签列表 |
| group\_member\_num | integer | 群成员人数 |
| union\_group\_openid | string | 跨应用关联群openid，当绑定了3方应用时有效 |

## 响应示例

**获取群信息**

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 11253 | 应用无接口访问权限 | 该接口仅白名单机器人可用，请联系平台运营申请权限 |
