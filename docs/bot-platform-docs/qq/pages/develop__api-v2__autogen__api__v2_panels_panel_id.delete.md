---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_panels_panel_id.delete.html
title: 删除指令面板
last_updated: 8/13/2026, 1:20:14 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除指令面板

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_panels_panel_id.delete.html
> 官方“上次更新”：8/13/2026, 1:20:14 PM

删除指定的指令面板。删除后该面板不再对任何用户或群生效

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/panels/{panel\_id} |
| HTTP Method | DELETE |
| 接口频率限制 | 10 QPM |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| panel\_id | string | 是 | 面板 ID |

### 请求示例

**删除面板**

## 响应

无

## 响应示例

**成功**

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 40030006 | 指令面板不存在 | 确认 panel\_id 是否正确 |
