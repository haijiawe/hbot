---
source: https://bot.q.qq.com/wiki/develop/nodesdk/message/message_template.html
title: 消息模板 v1.0.0
last_updated: 5/20/2026, 8:38:10 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 消息模板 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/message/message_template.html
> 官方“上次更新”：5/20/2026, 8:38:10 PM

为了丰富消息内容，SDK 提供了几种消息模板。

注意

-   发送消息时所有字段均使用`字符串类型`。
-   如果发送的消息中包含链接（网页、图片、视频链接等），**需要提前在[机器人管理端 (opens new window)](https://bot.q.qq.com/#/developer/developer-setting)报备**，操作流程：操作路径为：“开发设置” -> “消息 URL 配置”。

## 可用模板

-   [embed 消息](#embed-%E6%B6%88%E6%81%AF)
-   [链接+文本列表模板](#%E9%93%BE%E6%8E%A5%E3%80%81%E6%96%87%E6%9C%AC%E5%88%97%E8%A1%A8%E6%A8%A1%E6%9D%BF)
-   [文本+缩略图模板](#%E6%96%87%E6%9C%AC%E3%80%81%E7%BC%A9%E7%95%A5%E5%9B%BE%E6%A8%A1%E6%9D%BF)
-   [大图模板 34](#%E5%A4%A7%E5%9B%BE%E6%A8%A1%E6%9D%BF-34)
-   [大图模板 37](#%E5%A4%A7%E5%9B%BE%E6%A8%A1%E6%9D%BF-37)

## embed 消息

### 样式

![embed消息](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/embed.18d8bc6d.png)

### 使用示例

### 参数说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| embed | [MessageEmbed](/wiki/develop/nodesdk/model/message.html#messageembed) | embed 消息详情 |

注意

-   其中 embed.thumbnail 为选填，没有缩略图的可以不填。
-   embed.fields.name 为文本。

### 返回说明

返回[Message](/wiki/develop/nodesdk/model/message.html) 对象。

### 返回示例

## 链接、文本列表模板

### 样式(id=23)

![接入流程](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/msg-tpl-23.dcdba41f.png)

### 模板格式

### 字段描述

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| #DESC# | string | 描述 |
| #PROMPT# | string | 提示消息 |
| #LIST# | array | #LIST#数组 |

### LIST 结构

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| desc | string | 文本内容 |
| link | string | 链接，需要提前报备，如果不填就显示为文本，如果填了就显示为链接 |

#### 请求示例

## 文本、缩略图模板

### 样式(id=24)

![接入流程](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/msg-tpl-24.4656049a.png)

### 模板格式

### 字段描述

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| #DESC# | string | 描述 |
| #PROMPT# | string | 提示文本 |
| #TITLE# | string | 标题 |
| #METADESC# | string | 详情描述 |
| #IMG# | string | 图片链接 |
| #LINK# | string | 跳转链接 |
| #SUBTITLE# | string | 来源 |

#### 请求示例

## 大图模板 34

### 样式(id=34)

![接入流程](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/msg-tpl-34.57f8bc87.png)

### 模板格式

### 字段描述

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| #DESC# | string | 描述 |
| #PROMPT# | string | 提示消息 |
| #METATITLE# | string | 标题 |
| #METADESC# | string | 描述 |
| #METAICON# | string | 小图标 |
| #METAPREVIEW# | string | 大图 |
| #METAURL# | string | 跳转链接 |

#### 请求示例

## 大图模板 37

### 样式(id=37)

![接入流程](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/msg-tpl-37.2955062b.png)

### 模板格式

### 字段描述

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| #PROMPT# | string | 提示消息 |
| #METATITLE# | string | 标题 |
| #METASUBTITLE# | string | 子标题 |
| #METACOVER# | string | 大图，尺寸为 975\*540 |
| #METAURL# | string | 跳转链接 |

#### 请求示例
