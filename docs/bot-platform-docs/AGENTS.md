# HBot Bot 平台开发 Agent 团队

这些不是角色卡，是开发界面里可直接选择/安装的 Agent：每个都有自己的 `SKILL.md` 和 `agents/doubao.yaml`；平台 Agent 自带对应平台 reference 和官方文档快照，验收 Agent 带平台 reference 和跨平台闸门，用来直接提升开发/验收能力。

| Agent | 平台 | Skill 目录 | 主要能力 |
|---|---|---|---|
| QQ 官方机器人开发 | qq-official | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-qq-official` | QQ 官方文档全量快照 + 发消息、面板/菜单、群/频道与验收 |
| 飞书机器人开发 | feishu | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-feishu` | 飞书官方文档 146 页 + 事件回调、加密、发消息、图片/文件与验收 |
| Telegram 机器人开发 | telegram | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-telegram` | Telegram 官方 Bot API 全文 + long-poll、发送、附件与 429 退避 |
| Discord 机器人开发 | discord | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-discord` | Discord 官方 189 页 + Gateway v10、心跳、MESSAGE_CONTENT、发送与附件 |
| 钉钉机器人开发 | dingtalk | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-dingtalk` | 钉钉官方文档 233 页 + Stream、ACK、单聊/群发、sessionWebhook 与媒体 |
| 企业微信机器人开发 | wecom | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-wecom` | 企微核心页全文 + AES 回调、URL 验证、应用消息、群聊与媒体 |
| 微信机器人开发 | wechat | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-wechat` | 公众号/服务号 + 微信客服官方文档 45 页 + 回调、客服消息、sync_msg 与 HBot 边界 |
| 抖音机器人开发 | douyin | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-douyin` | 抖音 IM 客服、客服私信、私信事件、存量企业号私信与 HBot 边界 |
| OneBot 11 机器人开发 | onebot11 | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-onebot11` | OneBot 11 官方规范全文 + 正向 WS、事件、发送、引用与附件 |
| Webhook / 本地 / 自定义 Bot | local-custom | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-local-custom` | HMAC Webhook、local 试跑、custom 子进程协议与安全边界 |
| Bot 接入验收 | bot-acceptance | `C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\hbot-bot-acceptance` | 跨平台验收：hbot check、真实入站/出站、顺序、幂等与证据 |

## 怎么用

1. 在开发界面的 Agent/技能列表里选择对应 Agent。
2. 新装后如果列表没刷新，重进页面或重启一次客户端；以界面实际显示为准。
3. 直接说“帮我接入/排查/验收这个平台的 Bot”。
4. Agent 会先读自己 `references/` 里的平台文档和 HBot 契约，再动手。
5. 跨平台或不确定选哪个时，用主 Skill `bot-platform-development`；它会按平台矩阵分流。

## 覆盖边界

- QQ 官方：官方 sitemap 全量快照（423 页、54 端点、22 事件）。
- 飞书：146 页官方文档全文快照（消息、群、事件回调、鉴权、API 调用）。
- 钉钉：233 页官方文档全文快照（机器人、群/单聊、消息、卡片、事件）。
- 企业微信：42 个核心页全文 + 986 页服务端 API 官方导航索引（认证、回调、消息/事件格式、群聊、素材、智能机器人、客服）。
- 微信：公众号/服务号 27 页 + 微信客服 18 页官方文档快照；两套产品分开写。HBot 尚无 `wechat_mp`/`wechat_kf` adapter。
- 抖音：15 页官方文档快照，覆盖 IM 客服、客服私信、私信事件、主动私信、存量企业号私信与 DOP 事件；HBot 尚无 `douyin` adapter。
- Telegram：Bot API / Types / 入门 / FAQ 4 篇官方全文。
- Discord：官方仓库 developers/ 目录 189 页全量。
- OneBot 11：官方规范 19 页全量。
- Webhook/local/custom：HBot 自有协议，按代码和项目契约覆盖。
- 验收：不绑定单一平台，按统一闸门检查真实证据。
- **没有 Slack、个人微信、WhatsApp Agent**：HBot 当前没有这三个平台适配器，不要假装支持。微信 Agent 只覆盖公众号/服务号与微信客服，不含个人微信。

## 重新生成

项目内脚本：`docs/bot-platform-docs/scripts/build-agents.cjs`。重新跑会覆盖这 11 个 `hbot-*` Agent 目录，不动其他 Skill。
