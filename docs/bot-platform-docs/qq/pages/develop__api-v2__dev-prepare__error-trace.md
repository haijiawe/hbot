---
source: https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/error-trace/
title: 错误与调试
last_updated: 12/20/2023, 4:46:30 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 错误与调试

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/error-trace/
> 官方“上次更新”：12/20/2023, 4:46:30 PM

## 错误码

## 有关 traceID

在 openapi 的返回 http 头上，有一个 `X-Tps-trace-ID` 自定义头部，是平台的链路追踪 ID，如果开发者有无法自己定位的问题，需要找平台协助的时候，可以提取这个 ID，提交给平台方。

方便查询相关日志。
