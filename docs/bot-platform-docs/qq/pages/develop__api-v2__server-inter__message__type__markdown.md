---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/message/type/markdown.html
title: Markdown 消息
last_updated: 10/21/2026, 7:35:14 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# Markdown 消息

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/message/type/markdown.html
> 官方“上次更新”：10/21/2026, 7:35:14 PM

2026/04/23 能力更新说明

单聊场景、群聊场景自定义 Markdown 消息能力已开放到所有机器人均可使用，无需单独申请 Markdown 模版，频道场景目前需要内邀开通。

## 支持格式

### 标题

### 文字样式

### 链接

### 图片

对于 markdown 消息内的图片资源，请使用可在公网访问的资源 url，开放平台会下载转存该资源。

图片上传

若图片没有可公网访问的 URL，可以先将图片上传到平台，获取 `qqbot-media://` 引用后在 Markdown 中直接引用，无需依赖网络资源，详见 [素材管理](/wiki/develop/api-v2/server-inter/message/material-management.html)（消息类型 > 素材管理）。

### 有序列表

### 无序列表

### 列表嵌套

### 块引用

### 水平分割线

### 换多行

## 发送方式

自定义 markdown 消息使用示例：

markdown 模版消息的使用示例：

## 数据结构与协议

消息发送 markdown 字段值是一个 json object，具体字段如下：

| **属性** | **类型** | **必填** | **说明** |
| --- | --- | --- | --- |
| content | string | 否 | 自定义 markdown 文本内容 |
| custom\_template\_id | string | 否 | markdown 模版id，申请模版后获得 |
| params | Array | 否 | {key: xxx, values: xxx}，模版内变量与填充值的kv映射 |
