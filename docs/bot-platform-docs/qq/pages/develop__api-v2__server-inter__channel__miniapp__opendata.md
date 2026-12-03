---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/miniapp/opendata.html
title: 开放数据域加密
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 开放数据域加密

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/miniapp/opendata.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 背景

由于小程序没有用于跟平台接口进行后台鉴权使用的用户票据。 所以开发者在小程序前端鉴权会后，如果还需要将鉴权结果传递给自己的后台，做后台鉴权，这个时候在后台中需要机遇 session key 针对 rawData 进行签名验证来保证数据没有被篡改过。

## 开放数据加密-参考文档

https://q.qq.com/wiki/develop/game/frame/open-ability/signature.html
