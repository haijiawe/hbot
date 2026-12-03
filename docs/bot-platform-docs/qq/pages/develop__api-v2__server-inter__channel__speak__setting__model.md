---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/speak/setting/model.html
title: 频道消息频率设置对象 (MessageSetting)
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 频道消息频率设置对象 (MessageSetting)

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/speak/setting/model.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## MessageSetting

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| disable\_create\_dm | string | 是否允许创建私信 |
| disable\_push\_msg | string | 是否允许发主动消息 |
| channel\_ids | string 数组 | 子频道 id 数组 |
| channel\_push\_max\_num | uint32 | 每个子频道允许主动推送消息最大消息条数 |
