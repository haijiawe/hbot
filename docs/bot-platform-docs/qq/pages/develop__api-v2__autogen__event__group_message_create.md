---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_message_create.html
title: 群消息（全量模式）
last_updated: 11/16/2026, 5:13:05 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 群消息（全量模式）

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_message_create.html
> 官方“上次更新”：11/16/2026, 5:13:05 PM

当机器人开启了"接收所有消息"功能后，群里的每一条消息（不限于@机器人）都会推送此事件。 各字段含义与 GROUP\_AT\_MESSAGE\_CREATE 完全一致。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | GROUP\_MESSAGE\_CREATE |
| Intent | GROUP\_AND\_C2C\_EVENT (1<<25) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 消息 ID，可用于被动回复和撤回 |
| author | [GroupUser](#schema-groupuser) | 发送者 |
| content | string | 消息文本内容。  
消息中 @ 某成员时，会替换为 `<@` + 该成员的 member\_openid + `>`（如 `<@7A3B9C1D5E2F4A6B8C0D1E3F5A7B9C2D>`）；  
消息中 @全体成员时，会替换为 `<@all>`。  
被 @ 的成员列表见 mentions 字段 |
| group\_openid | string | 群 OpenID |
| timestamp | string | 消息发送时间，RFC3339 格式 |
| message\_type | integer | 消息内容类型 |
| message\_scene | [MessageScene](#schema-messagescene) | 消息场景上下文 |
| attachments | \[\][MessageAttachment](#schema-messageattachment) | 消息附件 |
| mentions | \[\][GroupMentionsUser](#schema-groupmentionsuser) | 消息中@的用户列表 |
| ark\_data | [ARKData](#schema-arkdata) | 结构化卡片消息数据 |
| msg\_elements | \[\][MsgElement](#schema-msgelement) | 消息元素列表 |
| union\_group\_openid | string | 跨应用关联群openid，当绑定了3方应用时有效 |

**GroupUser**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户唯一标识（OpenID 格式） |
| username | string | 用户昵称 |
| avatar | string | 用户头像 URL |
| bot | boolean | 是否为机器人 |
| union\_openid | string | 跨应用关联用户openid，当绑定了3方应用时有效 |
| member\_openid | string | 群成员 OpenID |
| member\_role | string | 群内角色。member=普通成员, admin=管理员, owner=群主 |
| member\_nickname | string | 群场景：用户在群内的昵称 |

**MessageScene**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| source | string | 场景来源。default=默认聊天窗口 |
| ext | \[\]string | 扩展数据列表，key=value 格式: msg\_idx=消息索引, 用于引用场景 ref\_msg\_idx=引用的消息索引 auth\_token=鉴权令牌 |

**MessageAttachment**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| url | string | 附件下载 URL |
| filename | string | 文件名 |
| width | integer | 图片宽度（像素），非图片附件无此字段 |
| height | integer | 图片高度（像素），非图片附件无此字段 |
| size | integer | 文件大小（字节） |
| content\_type | string | 附件内容类型（MIME 类型）: voice=语音消息 image/jpeg=JPEG 图片 image/png=PNG 图片 image/gif=GIF 图片 video/mp4=MP4 视频 file=群文件 |
| voice\_wav\_url | string | 语音消息 SILK 等转换后的 WAV 文件 URL |
| asr\_refer\_text | string | 语音消息 ASR 参考结果 |

**GroupMentionsUser**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户唯一标识（OpenID 格式） |
| username | string | 用户昵称 |
| bot | boolean | 是否为机器人 |
| member\_openid | string | 群成员 OpenID（群聊场景使用） |
| member\_role | string | 群内角色。member=普通成员, admin=管理员, owner=群主 |
| is\_you | boolean | 是否是@的当前bot |
| scope | string | all：@全体成员，single：指定@对象 |
| member\_nickname | string | 用户在群内的昵称 |

**ARKData**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| prompt | string | 卡片消息中的用户操作提示文本 |
| ark\_type | string | 卡片消息类型标识: tuwen = 图文 H5（如快手分享链接） feed = 图文卡片（群相册、频道帖子、分享卡片） miniapp = 小程序（微信小程序、QQ 小程序、哔哩哔哩等） map = 位置卡片 contact\_card = 好友名片 video\_share = 视频分享 music\_together = 一起听歌 picture = 图片 |
| ark\_name | string | 卡片消息类型的中文名称，如"图文 H5"、"小程序"、"图文卡片" |
| fields | object | 卡片消息字段，常见键名: tag/tags=来源标签, title=标题, desc=描述, jump\_url=跳转链接, preview=预览图, source=来源名称, source\_logo=来源图标, tag\_icon=标签图标, nickname=昵称, avatar=头像, address=地址 |

**MsgElement**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| msg\_idx | string | 消息元素在列表中的引用消息索引 |
| message\_type | integer | 消息内容类型: 0=普通文本, 3=结构化卡片, 101=并行消息, 102=聊天记录, 103=引用消息 |
| content | string | 消息正文内容 |
| attachments | \[\][MessageAttachment](#schema-messageattachment) | 该元素携带的附件 |
| ark\_data | [ARKData](#schema-arkdata) | 结构化卡片消息数据（message\_type=3 时有值） |
| msg\_elements | \[\][MsgElement](#schema-msgelement) | 嵌套消息元素列表（递归结构） |

### 事件示例

**示例1**

**示例2**

**示例3**
