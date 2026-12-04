# ZeroBot-Plugin 功能对照与 HBot 落点

> 结论先说：**HBot 没有把 ZeroBot-Plugin 原样搬进来，也没有把 100 多个 Go 插件塞进宿主。**
> 当前落地的是「平台动作 + 功能包宿主」这一层，加上 `community` 模板里的 88 个可复制功能包。
> 下表按 ZeroBot-Plugin README 的分类逐项标注：**已落地 / 可替代 / 需平台 API / 不做**。
> 状态是工程判断，不是“ZeroBot 有、HBot 就必须有”的承诺；括号里的“部分”表示只覆盖了子集。

按表内分类行统计（不是插件个数）：**已落地 84 行（其中 24 行为替代/需配置实现）、可替代 15 行、需平台 API 0 行、不做 12 行，共 111 行**。
其中“已落地”很多只是子集，例如群管只覆盖 5 个平台、点歌只返回链接；88 个 `community` 功能包是实际代码，和分类行不是一一对应。`bilicover` 是 HBot 侧「远程图片出站」的示例包，不对应 ZeroBot 的单独插件，所以不改变这 111 行的分类统计。

## 1. 状态定义

| 状态 | 含义 |
|---|---|
| **已落地** | 当前仓库有对应功能包，或宿主已有对应能力；说明列写清覆盖范围 |
| **可替代** | 不需要新增宿主能力，按 `src/features/<id>/` 的 TypeScript 功能包写即可；可能还没有写 |
| **需平台 API** | 依赖平台专有事件/音频/图片/账号/外部服务凭据，不能在纯 TS 里凭空实现 |
| **不做** | NSFW、涩图、性暗示、辱骂、骚扰、约炮、任意代码执行、任意协议注入等；按项目边界明确不实现 |

## 2. 当前已落地的 88 个功能包

| 功能包 | 覆盖的 ZeroBot 类功能 | 说明 |
|---|---|---|
| `system` | 插件控制 / 帮助 | `/帮助`、`/功能`；会话开关由 Web / `bot_feature_set` 管，不靠群命令 |
| `checkin` | 签到得分 | 签到、积分、`/我的`；按 UTC+8 记录连续天数，每连续 7 天额外 +7 分；没有签到背景、等级图，钱包由 `wallet` 只读汇总 |
| `rules` | 群规/固定回复 | 纯文本命令，适合做群规、公告 |
| `guard` | 违禁词检测 | 默认风控词 + 刷屏提醒 + KV 记录；可用配置 `words` 覆盖词表，不自动踢人/禁言，不接百度审核 |
| `keyword` | 词典匹配 / 关键词回复 | 配置 `replies`；不是概率词库，不替代完整 `thesaurus` |
| `dice` | 掷骰（ZeroBot 无完全同名） | `/roll 2d6`，纯随机 |
| `draw` | 抽卡（通用） | 单抽/十连、稀有度比较；卡池由会话配置，不是原神角色/卡池数据 |
| `rank` | 签到/财富排行 | `/排行榜` 按签到积分排前 10；`/财富榜` 汇总 `points:` 与 `coins:`；不是独立账本或全量排行 |
| `poll` | 投票 | 创建、投票、结束；群内 KV 状态 |
| `quote` | 随机语录 | 抽一句会话配置的语录；不是 VTB 语料库 |
| `pick` | 选择困难症 | `/选择 A B C`，纯随机 |
| `translate` | 翻译 | `ctx.ai`；默认关闭，需要项目模型配置 |
| `guess` | 猜成语/猜单词的同类 | 猜数字状态机；不是 ZeroBot 的成语/单词题库 |
| `fortune` | 每日运势 / 求签 | UTC+8 日期 + 用户稳定哈希；文本，不是图片签 |
| `weather` | 天气（ZeroBot 无同名） | 默认关闭，`ctx.http` 访问 `wttr.in`；需允许主机 |
| `music` | 点歌 | 网易云搜索 + 链接；不发音频，不是 QQ/酷狗/酷我/咪咕多源 |
| `rss` | RSSHub / 早报 | 单次读取 RSS/Atom 前 3 条；不是订阅轮询/推送 |
| `tarot` | 塔罗牌 | 22 张大阿卡纳，正位/逆位文本；不发图片 |
| `poker` | 抽扑克 | 52 张牌，1–5 张无重复抽取；纯文本 |
| `wordle` | 猜单词 | 5 字母英文词、6 次机会；按会话 + 发送者存 KV，30 分钟 TTL |
| `chatcount` | 聊天时长统计 | 读本会话最近 50 条历史，统计发言数、参与人数和这段历史的活跃跨度；不是全量计数，也不是完整聊天时长报表 |
| `sleep_manage` | 睡眠管理 | `/晚安` / `/早安` / `/睡眠`；保存最近一次睡眠，并按最近 7 次已结算时长显示平均；UTC+8 计算，不设定时提醒 |
| `drift_bottle` | 漂流瓶 | 文本投递、随机捞取；按会话隔离，7 天 TTL，不保存发送者，不含图片/语音 |
| `handou` | 猜成语 | 20 个常见 4 字成语，最多 8 次；按会话存 KV，提示正确位置字数，不是完整题库 |
| `joke` | 笑话 | 内置 20 条笑话随机抽取；不发图片、不接外部 API |
| `omikuji` | 浅草寺求签 | 15 支本地签文，随机抽取；不是真实寺院、不发图片 |
| `chrev` | 英文字符翻转 | `/反转 文字` 按 Unicode 码点倒序；最多 200 字 |
| `word_count` | 聊天热词 | 最近 50 条 inbound，中文二元组 + 英文词频，最多前 10；不是 NLP |
| `dish` | 程序员做饭指南 | 12 道家常菜，按菜名查食材/步骤/提示；不是完整菜谱库 |
| `reborn` | 投胎 | 随机组合虚构地域、身份、天赋和人生预告；纯文本 |
| `cpstory` | CP 短打 | `/cp 小明 小红` 从 12 个原创模板抽一段；不读资料、不生成图片 |
| `chouxianghua` | 抽象话 | 30 组固定词替换，长词优先；不是翻译/模型生成 |
| `breakrepeat` | 打断复读 | 同会话连续第 3 条相同普通消息提醒一次；命令消息跳过，10 分钟 TTL |
| `thesaurus` | 词典匹配 | 默认关闭；配置 `entries`，命中后从多条候选回复随机选一条；不抢 `/命令` |
| `kfccrazythursday` | 疯狂星期四 | 12 条玩梗文案，带“不收钱”声明；不接支付 |
| `tiangou` | 舔狗日记 | 20 条自嘲文本，带“别当真/别打扰别人”尾巴；不读用户资料 |
| `tracemoe` | 动漫截图搜番 | `/搜番 <图片直链>` 或直接发图，读取 trace.moe 公开结果，显示作品、集数、时间点与相似度并尽力发预览图；默认关闭，需要 `permissions.http` 允许 `api.trace.moe`，预览图还需要 `capabilities.send`；只接受公开图片 URL，Telegram 只有 `file_id` 时会提示用法 |
| `crypter` | 奇怪语言加解密 | `/加密` / `/解密`；英文 ROT13、CJK 固定偏移；可逆但非安全加密 |
| `drawlots` | 多功能抽签 | 12 支本地签，`/抽签` 或 `/抽签 3`，1–5 支、允许重复；不发图片 |
| `emozi` | 颜文字抽象 | 14 种情绪到颜文字的映射；没有参数时随机，不生成图片 |
| `emojimix` | 合成 emoji | 恰好两个 emoji 时，把 Emoji Kitchen 公开合成图 URL 交给 `ctx.sendImage`；默认关闭，需要 `capabilities.send` 与 `permissions.http` 允许 `www.gstatic.com`；不下载、不缓存、不拼字节，无合成图时沉默 |
| `mcfish` | 钓鱼模拟器 | `/钓鱼` 30 秒冷却、`/鱼篓`、`/卖鱼`；鱼篓 20 条上限，卖鱼写入 `coins:` |
| `nihongo` | 日语语法 | 10 条基础助词/句型速查卡；不是教材，也不做变形引擎 |
| `wallet` | 钱包 | 只读汇总签到积分与钓鱼鱼币；不支持转账、没有独立账本 |
| `hyaku` | 百人一首 | 10 首公版和歌原文 + 中文意译；不是全 100 首，也不是学术译本 |
| `book_review` | 书评 | 10 条公版书摘 + 一句短评；不接豆瓣/微信读书，不抓取外部书评 |
| `bilibiliparse` | B 站视频解析 | `/b站 BV...` / `/b站 av...` 读取公开视频标题、UP 主和播放量；默认关闭，需要允许 `api.bilibili.com`，不下载视频 |
| `github` | GitHub 搜索 | `/github rust` 搜索公开仓库前 3 条；默认关闭，需要允许 `api.github.com`，不带 token |
| `warframeapi` | Warframe 世界状态 | `/warframe` 读取 PC 端地球/金星/火卫二周期；默认关闭，需要允许 `api.warframestat.us` |
| `bilibili` | B 站公开信息 | `/biliuser 2` 读取公开用户卡昵称、等级、粉丝和签名；`/bili视频 BV...` 读取公开视频标题、UP 主、播放/互动数据和链接；默认关闭，需要允许 `api.bilibili.com`，不带登录 Cookie |
| `bilicover` | B 站视频封面（远程图片示例） | `/bili封面 BV...` 读取公开视频 `pic` 并交给 `ctx.sendImage`；默认关闭，需要 `capabilities.send`，并允许 `api.bilibili.com` 与封面域名（如 `i1.hdslb.com`）；不下载视频 |
| `ymgal` | 月幕 Galgame 资料 | `/galgame 近月少女的礼仪` 查询月幕公开档案，显示中文名/原名、品牌、发售日、中文版与详情链接；默认关闭，需要 `capabilities.send` 与 `permissions.http` 允许 `www.ymgal.games`、`cdn.ymgal.games`；OAuth 凭据从功能配置读取，只给 `restricted === false` 的条目发封面，不登录用户 |
| `kokomi` | 原神玩家公开资料 | `/kokomi 100000001` 读取 Enka.Network 公开角色橱窗，显示昵称、UID、冒险等阶、世界等级、成就、深渊和展示角色数量；默认关闭，需要 `permissions.http` 允许 `enka.network`；不登录米游社、不读 Cookie、不渲染完整面板图 |
| `steam` | Steam 商店搜索 | `/steam portal` 搜索公开商店前 3 条，显示价格与平台；默认关闭，需要允许 `store.steampowered.com`，不接 Web API key |
| `ygocdb` | 游戏王卡查 | `/查卡 青眼白龙` 查询公开卡库第一条；默认关闭，需要允许 `db.ygoprodeck.com` |
| `ygotrade` | 游戏王卡价 | `/查价 青眼白龙` 显示公开卡价参考；默认关闭，需要允许 `db.ygoprodeck.com`，不是交易报价 |
| `minecraftobserver` | Minecraft 服务器状态 | `/mc play.hypixel.net` 读取公开在线状态、玩家数、版本和 MOTD；默认关闭，需要允许 `api.mcsrvstat.us`；只查一次，不做订阅推送 |
| `movies` | 猫眼电影列表 | `/今日电影` / `/预售电影` 读取猫眼公开列表前 5 条文本；默认关闭，需要允许 `m.maoyan.com`；不抓海报、不登录 |
| `b14` | base16384 风格编码 | 14 位字表，每个 UTF-16 码元写 2 个 CJK 字符；HBot 自有格式，不与 ZeroBot 互通 |
| `base64gua` | 六十四卦编码 | 用 64 个六十四卦符号，每个 UTF-16 码元写 3 个符号；不是原版 TEA |
| `baseamasiro` | 天城文编码 | 用 U+0900–U+093F 的 64 个码位；不是梵语转写，不与原版互通 |
| `hitokoto` | 一言 | 20 条本地短句；不接 hitokoto API |
| `nbnhhsh` | 缩写释义 | 20 条本地网络缩写；不接 nbnhhsh API，不猜未收录词 |
| `vtb_quotation` | 主播语录 | 20 条原创虚拟主播口吻；不指向真实主播 |
| `wtf` | 今日签 | `/今日签` 按发送者 + UTC+8 日期做稳定哈希，抽运势和宜忌；纯文本，不是图片运势 |
| `novel` | 小说 | `/小说` 从 6 段中国古典公版小说开头里抽一段；不抓站点、不登录、不存储全文 |
| `pig` | 来份猪猪 | `/猪猪` 内置 3 段 ASCII 图案 + 5 句语录；不是图片源 |
| `event` | 事件提醒 | `/事件` 会话级本地提醒，`ctx.kv` 存最多 50 条并按日期算剩余天数；OneBot 入群申请已进群事件底座，但 `event` 包仍只做本地提醒 |
| `font` | 文字图 | `/文字图 文本` 生成 `placehold.co` 占位图 URL 并 `ctx.sendImage`；不是本地字体渲染 |
| `gif` | 来点猫 | `/来点猫` 发 `cataas.com` 随机猫 GIF；公开图源替代，不是原始素材库 |
| `midicreate` | MIDI 制作 | `/做音乐` 本地构造标准 MIDI 字节，`ctx.files.writeBytes` 落盘后 `ctx.sendFile`；不依赖 timidity |
| `ahsai` | 阿黑说 | `/阿黑说 文本` 走 Google Translate TTS（`tl=zh-CN`）并 `ctx.sendAudio`；不是本地语音模型 |
| `alipayvoice` | 支付宝到账语音 | `/支付宝到账` 固定文案 TTS + 语音出站；纯娱乐，不接支付 |
| `jptingroom` | 日语听力 | `/日语 文本` 走 `tl=ja` TTS 并 `ctx.sendAudio`；不是听力题库 |
| `airecord` | AI 声聊 | `ctx.ai.complete` 生成 60 字内短回复，先回文字再 TTS；不是语音转文字 |
| `hs` | 炉石 | `/炉石 关键词` 调暴雪官网公开卡牌库按名称搜索；单次约 1–30 KB，不搜卡牌描述 |
| `guessmusic` | 猜歌 | `/猜歌` 用 iTunes Search 取 30 秒 `previewUrl` 发语音，答案存会话 KV；不是完整曲库 |
| `animetrace` | AnimeTrace 识图 | `/识图` 把图片直链 POST 到 `api.animetrace.com`，解析角色/作品；需 `ctx.http.post` |
| `danbooru` | 来张图 | `/来张图` 从 nekos.best SFW 端点取图；不是 DeepDanbooru 标签识别 |
| `jandan` | 无聊图 | `/无聊图` 从煎蛋公开页面正则取一张原图；不解析评论、不做成人分级 |
| `saucenao` | 搜图 | `/saucenao <图片直链>` 调 SauceNAO JSON API，相似度 ≥50 取前 3；需配置 `apiKey` |
| `bilibilipush` | B 站动态 | `/b站动态 UID` 读公开空间动态前 3 条；需配置 `cookie`，无 Cookie 会提示 412 |
| `wantquotes` | 据意查句 | `/名言 关键词` 调 wantquotes 语义检索；需配置 `unionid|secret` token |
| `shindan` | shindan | `/占卜 名字`；配置 `endpoint` 时走 Shindanmaker 兼容代理，未配置时用本地确定性占卜兜底 |
| `qzone` | QQ 空间 | `/空间动态` 读取用户自备 `feedUrl`（JSON/RSS）；不内置私有 Qzone 登录接口 |
| `baiduaudit` | 百度内容审核 | `/审核 文本` 先取百度 access token，再 POST 文本审核；需配置 `apiKey`/`secretKey` |
| `realcugan` | Real-CUGAN | `/超分 <图片直链>` POST 用户配置的 `endpoint`，约定返回 `{image}` 或 `{url}`；不是公共托管服务 |
| `aiimage` | AI 画图 | `/画图 提示词` 默认走 Pollinations 公开图片 URL，可由配置 `aiimage.endpoint` 覆盖；不内置模型密钥 |

## 3. 高优先级分类

| ZeroBot 分类 | 代表插件 | 状态 | 说明 / HBot 落点 |
|---|---|---|---|
| 插件控制 | 内置插件启停/服务列表 | **已落地（部分）** | `system` + 会话功能开关 + `bot_feature_set`；没有 `/全局响应`、`/沉默`、按群批量启停、服务列表 |
| 聊天 | `chat` | **可替代** | 一个 `onMessage` 包 + 配置即可；OneBot 戳一戳已进群事件底座，空调、群温度仍没有 |
| 聊天时长统计 | `chatcount` | **已落地（部分）** | `chatcount` 统计最近 50 条用户消息的发言数、参与人数与活跃跨度；没有全量计数，也不是完整时长报表 |
| 睡眠管理 | `sleep_manage` | **已落地（部分）** | `sleep_manage` 保存最近一次晚安并在早安时结算，显示最近 7 次平均；不设定时提醒、不跨群 |
| 违禁词检测 | `antiabuse` | **已落地（部分）** | `guard` 默认词表 + 配置覆盖 + 刷屏；没有群命令增删词、不接百度审核 |
| ATRI | `atri` | **可替代** | 用 `ctx.ai` 或角色卡做人格；不是 ATRI 语料 1:1 |
| 群管 | `manager` | **已落地（部分）** | 宿主 C7：OneBot 10 个（含入群审批）、QQ 官方 8 个（含入群审批、`join_request_id` 精确审批、群申请列表查询、群黑名单增删与分页查询、机器人级自动审批策略 CRUD / 执行 / 白名单）、Telegram 8 个（含入群审批）、Discord 5 个（含改昵称）、飞书 4 个、企业微信 1 个（应用群踢人）；群事件底座已接 OneBot（入群/退群/申请/戳一戳/撤回）、Telegram（入群/退群/申请）与飞书（入群/退群/撤回），`admin` 自动欢迎与入群申请说明；精华、定时提醒、翻牌、赞我没做 |
| AI 声聊 | `airecord` | **已落地（替代/部分）** | `airecord` 用 `ctx.ai` 生成短回复并 TTS 出站；不是语音转文字 |
| 定时指令触发器 | `job` | **已落地（宿主层，部分）** | 宿主有 timer/job 调度；`ctx.feature` / `ctx.command` 还没挂到 schedule/job |
| 群管定时器 | `timer` | **已落地（宿主层，部分）** | 同上；`ctx.group` 只挂 `onMessage`，定时禁言还没有显式会话上下文 |
| 好友申请/群邀请 | `event` | **已落地（本地替代）** | `event` 做会话级本地事件提醒；OneBot 入群申请已归一化成 `join_request`，加好友/邀请仍未接入 |
| 自动撤回 | `autowithdraw` | **可替代** | 群事件底座已提供 `message_recalled` 观察；按关键词自动撤回仍需要把触发者消息与出站消息关联，再调 `ctx.group.perform("recall")` |

## 4. 中优先级分类

| ZeroBot 分类 | 代表插件 | 状态 | 说明 / HBot 落点 |
|---|---|---|---|
| ahsai TTS | `ahsai` | **已落地（公开接口）** | `ahsai` 用 Google Translate TTS（`tl=zh-CN`）+ `ctx.sendAudio`；公开服务，非本地模型 |
| AIfalse | `ai_false` | **可替代** | 机器/服务状态可用宿主 health；不需要独立插件 |
| AI 画图 | `aiimage` | **已落地（公开接口/可配置）** | `aiimage` 默认走 Pollinations 公开图片 URL，可配置 `aiimage.endpoint`；不内置密钥 |
| AIWife | `aiwife` | **可替代** | 抽签文本可做；随机图片需授权素材与审核 |
| 支付宝到账语音 | `alipayvoice` | **已落地（公开接口）** | `alipayvoice` 固定文案 TTS + `ctx.sendAudio`；纯娱乐，不接支付 |
| AnimeTrace | `animetrace` | **已落地（公开接口）** | `animetrace` 用 `ctx.http.post` 调 AnimeTrace 公开识图接口；需图片入站与主机授权 |
| base16384 | `b14` | **已落地（部分）** | `b14`：14 位字表编解码；HBot 自有格式，不与 ZeroBot 互通 |
| 百度内容审核 | `baiduaudit` | **已落地（需密钥）** | `baiduaudit` 先取百度 token 再 POST 文本审核；需 `apiKey`/`secretKey` 与主机授权 |
| base64 卦 | `base64gua` | **已落地（部分）** | `base64gua`：64 卦符号编解码；不是原版 TEA |
| base 天城文 | `baseamasiro` | **已落地（部分）** | `baseamasiro`：64 个天城文码位编解码；不与原版互通 |
| bilibili 用户信息 | `bilibili` | **已落地（部分）** | `bilibili` 读取公开用户卡昵称、等级、粉丝和签名，另可读取公开视频标题、UP 主、播放/互动数据；不带登录 Cookie，不读私信/动态 |
| b 站解析 | `bilibiliparse` | **已落地（部分）** | `bilibiliparse` 解析 BV/av 号并读取公开视频标题、UP 主、播放量；不下载视频，不带登录 Cookie |
| b 站推送 | `bilibilipush` | **已落地（需 Cookie）** | `bilibilipush` 读 B 站公开空间动态前 3 条；需配置 `cookie`，无 Cookie 会提示 412，不是订阅推送 |
| 书评 | `book_review` | **已落地（部分）** | `book_review`：10 条公版书摘 + 一句短评；不是豆瓣/微信读书书评 |
| 选择困难症 | `choose` | **已落地** | `pick` |
| 抽象话 | `chouxianghua` | **已落地** | `chouxianghua`：30 组固定词替换，长词优先；不是翻译/模型生成 |
| 英文字符翻转 | `chrev` | **已落地** | `chrev`：`/反转 文字` 按 Unicode 码点倒序，最多 200 字 |
| coser | `coser` | **不做** | 图片来源、版权与合规不可控；不做随机图源 |
| cp 短打 | `cpstory` | **已落地** | `cpstory`：`/cp A B` 从 12 个原创模板抽一段；不读资料、不生成图片 |
| 奇怪语言加解密 | `crypter` | **已落地（部分）** | `crypter`：英文 ROT13、CJK 固定偏移；可逆但非安全加密 |
| 今日早报 | `dailynews` | **可替代** | `rss` / HTTP 拉取；不是固定早报源 |
| DeepDanbooru | `danbooru` | **已落地（替代）** | `danbooru` 从 nekos.best SFW 端点取图；不是 DeepDanbooru 标签识别 |
| 嘉然 | `diana` | **可替代** | 文本/小作文可用 `ctx.ai`；不是原语料 |
| 程序员做饭指南 | `dish` | **已落地（部分）** | `dish`：12 道家常菜，按菜名查食材/步骤/提示；不是完整菜谱库 |
| 多功能抽签 | `drawlots` | **已落地（部分）** | `drawlots`：12 支签、1–5 支；没有图片签和附件素材 |
| 漂流瓶 | `drift_bottle` | **已落地（部分）** | `drift_bottle` 文本投递/随机捞取，7 天 TTL；不含图片、语音和回复链 |
| 合成 emoji | `emojimix` | **已落地（部分）** | `emojimix` 把 Emoji Kitchen 公开合成图 URL 交给远程图片出站；只覆盖表内约 150 个常见 emoji，无合成图时沉默，不下载/缓存 |
| 颜文字抽象 | `emozi` | **已落地（部分）** | `emozi`：14 种情绪映射；不是任意文本转颜文字 |
| 字体渲染 | `font` | **已落地（替代）** | `font` 用 `placehold.co` 生成占位文字图；不是本地字体渲染 |
| 每日运势 | `fortune` | **已落地** | `fortune`（文本，不含底图） |
| 笑话 | `funny` | **已落地** | `joke`：20 条内置笑话随机抽取；不是外部笑话 API |
| 原神抽卡 | `genshin` | **可替代** | `draw` 可做通用抽卡；原神角色/卡池数据要另配 |
| gif | `gif` | **已落地（替代）** | `gif` 发 `cataas.com` 随机猫 GIF；不是原始素材库 |
| GitHub 搜索 | `github` | **已落地（部分）** | `github` 搜索公开仓库前 3 条；默认关闭，需允许 `api.github.com`，未认证请求有速率限制 |
| 猜歌 | `guessmusic` | **已落地（公开接口）** | `guessmusic` 用 iTunes Search 的 30 秒 `previewUrl` 发语音，答案存会话 KV；不是完整曲库 |
| 猜成语 | `handou` | **已落地（部分）** | `handou` 20 个常见成语、8 次机会；不是完整成语题库 |
| 一言 | `hitokoto` | **已落地（部分）** | `hitokoto`：20 条本地短句；不是 hitokoto API |
| 炉石 | `hs` | **已落地（公开接口）** | `hs` 用暴雪官网公开卡牌库按名称搜索；单次约 1–30 KB，不搜描述、不保证全量卡池 |
| 百人一首 | `hyaku` | **已落地（部分）** | `hyaku`：10 首公版和歌 + 中文意译；不是全 100 首 |
| 注入指令 | `inject` | **不做** | 任意 CQ 码注入，绕过平台契约；不做 |
| 煎蛋 | `jandan` | **已落地（公开页面）** | `jandan` 从煎蛋公开页面取一张原图；不解析评论、不做成人分级 |
| 日语听力 | `jptingroom` | **已落地（公开接口）** | `jptingroom` 用 Google Translate TTS（`tl=ja`）+ `ctx.sendAudio`；不是听力题库 |
| 疯狂星期四 | `kfccrazythursday` | **已落地** | `kfccrazythursday`：12 条玩梗文案，带“不收钱”声明；不接支付 |
| LLM 聊天/总结 | `llm` | **已落地（宿主层，部分）** | `ctx.ai`；群聊总结需要 history + token 预算，尚未做功能包 |
| kokomi 原神面板 | `kokomi` | **已落地（部分）** | `kokomi` 只读 Enka.Network 公开角色橱窗，输出玩家名片、成就、深渊与展示角色数量；不渲染完整面板图 |
| lolicon | `lolicon` | **不做** | NSFW/随机图源 |
| 桑帛云 API | `lolimi` | **不做** | 含软色情、辱骂、未授权内容 |
| MagicPrompt | `magicprompt` | **可替代** | `ctx.ai` 文本生成 |
| 钓鱼模拟器 | `mcfish` | **已落地（部分）** | `mcfish`：钓鱼/鱼篓/卖鱼，30 秒冷却、20 条上限；不是完整模拟器 |
| MIDI 制作 | `midicreate` | **已落地（本地生成）** | `midicreate` 本地构造标准 MIDI 字节，`ctx.files.writeBytes` 落盘后 `ctx.sendFile`；不依赖 timidity |
| Minecraft 监控 | `minecraftobserver` | **已落地（部分）** | `minecraftobserver` 单次查询公开服务器状态、玩家数、版本和 MOTD；没有订阅 job/定时推送 |
| 猫眼电影 | `movies` | **已落地（部分）** | `movies` 单次读取猫眼公开今日/预售列表前 5 条文本；不抓海报、不登录 |
| 摸鱼 | `moyu` | **可替代** | HTTP + job |
| 摸鱼人日历 | `moyu_calendar` | **可替代** | HTTP + job |
| 点歌 | `music` | **已落地（部分）** | `music` 只做网易云搜索+链接；QQ/酷狗/酷我/咪咕、音频发送未做 |
| 本地涩图 | `nativesetu` | **不做** | NSFW |
| 拼音首字母释义 | `nbnhhsh` | **已落地（部分）** | `nbnhhsh`：20 条本地缩写；不是 nbnhhsh API |
| 日语语法 | `nihongo` | **已落地（部分）** | `nihongo`：10 条基础语法卡；不是完整语法库 |
| 牛牛大作战 | `niuniu` | **不做** | 性暗示/低俗 |
| 小说 | `novel` | **已落地（替代）** | `novel` 内置 6 段中国古典公版小说开头；不抓站点、不登录 |
| NSFW 识别 | `nsfw` | **不做** | 用户明确不做 NSFW；连检测也不引入 |
| 抽 wife | `nwife` | **可替代** | 抽签文本可做；图片需用户素材与审核 |
| 浅草寺求签 | `omikuji` | **已落地（部分）** | `omikuji` 15 支本地签文；不是真实寺院求签、不发图片 |
| 抽扑克 | `poker` | **已落地** | `poker`：52 张牌、1–5 张无重复抽取；纯文本 |
| 来份猪猪 | `pig` | **已落地（替代）** | `pig` 内置 3 段 ASCII 图案 + 5 句语录；不是图片源 |
| 群老婆 | `qqwife` | **不做** | 性暗示、骚扰与关系绑定 |
| QQ 空间 | `qzone` | **已落地（需自备源）** | `qzone` 读用户自备 `feedUrl`（JSON/RSS）；不内置私有 Qzone 登录接口 |
| Real-CUGAN | `realcugan` | **已落地（需自建端点）** | `realcugan` POST 用户配置的 `endpoint`，约定返回 `{image}`/`{url}`；不是公共托管服务 |
| 投胎 | `reborn` | **已落地** | `reborn`：随机组合虚构地域、身份、天赋和人生预告；纯文本 |
| 打劫 | `robbery` | **不做** | 骚扰/负面互动 |
| RSSHub | `rsshub` | **已落地（部分）** | `rss` 单次读取；不是订阅轮询/job 推送 |
| 在线代码运行 | `runcode` | **不做** | 任意代码执行；沙箱不应开放 |
| 搜图 | `saucenao` | **已落地（需密钥）** | `saucenao` 调 SauceNAO JSON API，相似度 ≥50 取前 3；需配置 `apiKey` |
| 签到得分 | `score` | **已落地（部分）** | `checkin` 积分/签到/连续天数；背景、等级图未做；钱包由 `wallet` 汇总 |
| 沙雕 app | `shadiao` | **可替代** | HTTP/文本接口 |
| shindan | `shindan` | **已落地（可配置/本地兜底）** | `shindan` 配置 `endpoint` 时走 Shindanmaker 兼容代理，未配置时本地确定性占卜兜底 |
| steam | `steam` | **已落地（部分）** | `steam` 搜索公开商店条目；不接 Steam Web API key，不读账号数据、不查在线状态 |
| 塔罗牌 | `tarot` | **已落地** | `tarot`：22 张大阿卡纳、正位/逆位文本；图片仍未做 |
| 舔狗日记 | `tiangou` | **已落地** | `tiangou`：20 条自嘲文本，带“别当真/别打扰别人”尾巴；不读用户资料 |
| 搜番 | `tracemoe` | **已落地（部分）** | `tracemoe` 用 trace.moe 公开 GET 接口识别动漫截图，显示作品/集数/时间点/相似度并尽力发预览图；只接受公开图片 URL，Telegram 只有 `file_id` 时提示用法 |
| 翻译 | `translation` | **已落地** | `translate`（`ctx.ai`，默认关闭） |
| vtb 语录 | `vtb_quotation` | **已落地（部分）** | `vtb_quotation`：20 条原创虚拟主播口吻；不是真实 VTB 语料 |
| 钱包 | `wallet` | **已落地（部分）** | `wallet` 只读汇总签到积分与钓鱼鱼币；不支持转账、没有独立账本 |
| 据意查句 | `wantquotes` | **已落地（需 token）** | `wantquotes` 调 wantquotes 语义检索；需配置 `unionid|secret` token |
| 星际战甲 | `warframeapi` | **已落地（部分）** | `warframeapi` 读取 PC 端地球/金星/火卫二周期；默认关闭，需允许 `api.warframestat.us` |
| 抽老婆 | `wife` | **可替代** | 抽签文本可做；图片需用户素材与审核 |
| 聊天热词 | `word_count` | **已落地（部分）** | `word_count` 读最近 50 条，中文二元组 + 英文词频；不是 NLP 分词/全量统计 |
| 猜单词 | `wordle` | **已落地** | `wordle`：5 字母英文词、6 次机会、KV 状态与 TTL |
| 鬼东西 | `wtf` | **已落地（替代）** | `wtf` 按发送者 + UTC+8 日期稳定抽运势/宜忌；纯文本，不是图片运势 |
| 小红书文案 | `xhstext` | **可替代** | `ctx.ai` 文本生成 |
| 游戏王卡查 | `ygocdb` | **已落地（部分）** | `ygocdb` 按卡名查公开卡库第一条；不是完整卡组/规则引擎 |
| 游戏王卡价 | `ygotrade` | **已落地（部分）** | `ygotrade` 显示公开卡价参考；不是交易报价，不接交易平台 |
| 月幕 galgame | `ymgal` | **已落地（部分）** | `ymgal` 查询公开档案文字与详情；非限制级条目才发封面，需要配置 OAuth 凭据；不是完整图片/角色库 |
| 遇见 API | `yujn` | **不做** | 软色情/低俗/未授权内容 |

## 5. 低优先级分类

| ZeroBot 分类 | 代表插件 | 状态 | 说明 / HBot 落点 |
|---|---|---|---|
| AI 聊天配置 | `aichatcfg` | **已落地（宿主层，部分）** | 模型配置在 Bot 设置；不在群里用命令改 key |
| AI 聊天 | `aichat` | **已落地（宿主层，部分）** | `ctx.ai` + 角色扮演/触发策略；概率、温度按 Bot 配置 |
| 骂人 | `curse` | **不做** | 辱骂/攻击性内容 |
| 词典匹配 | `thesaurus` | **已落地（部分）** | `thesaurus` 默认关闭；配置 `entries`，命中后从多条候选回复随机选一条；没有权重/多词库 |
| 打断复读 | `breakrepeat` | **已落地（部分）** | `breakrepeat` 同会话连续第 3 条相同普通消息提醒一次；命令跳过，10 分钟 TTL |

## 6. 为什么不按原样全量移植

1. **平台动作不能交给项目代码直接打协议。** ZeroBot 的 Go 插件直接调 OneBot action；HBot 把群管做成宿主契约，项目代码只拿 `ctx.group.perform`。
2. **不是所有平台都有同一套能力。** QQ 官方有 8 个群管动作（含 `approve_join` / `reject_join` / 群黑名单增删）并提供入群申请列表（`ctx.group.listJoinRequests`）、群黑名单列表（`ctx.group.listBlacklist`）、群成员列表（`ctx.group.listMembers`）与机器人级自动审批策略（`listJoinApprovalStrategies` / `createJoinApprovalStrategy` / `updateJoinApprovalStrategy` / `deleteJoinApprovalStrategy` / `executeJoinApprovalStrategy` / `updateJoinApprovalWhitelist`）；Telegram 有 8 个（含按 chat + user 的入群审批，不认 `requestId`，没有成员列表接口），OneBot 10 个（含用 `flag` 的入群审批，成员列表走 offset），Discord 5 个（含改昵称与成员列表），飞书 4 个（含成员列表），企业微信 1 个（本应用群聊踢人与成员列表）；钉钉/webhook/local/custom 当前明确 `HBOT_GROUP_UNSUPPORTED`。
3. **很多插件依赖外部图片/音频/登录态。** 这些不是“写个 TS 文件”就能完成，需要平台 API、账号、素材与合规审核。
4. **一部分功能本身越界。** NSFW、涩图、牛牛、群老婆、约炮、骂人、打劫、任意代码执行、任意 CQ 注入等，按项目边界不做。
5. **全量照搬会制造假支持。** 没有真实平台账号和权限验收的适配器，只能写“目录可见”，不能画成可用。

## 7. 推荐下一步顺序

1. **把 `music` / `rss` / `weather` 做深**：订阅轮询、音频发送、真实第三方接口与失败重试；飞书、Discord 群管已补，但都还没有真实凭据验收。
2. **补“文本型”高频包**：`wallet` / `drawlots` / `emozi` / `nihongo` / `crypter` / `hyaku` / `book_review` / `b14` / `base64gua` / `baseamasiro` / `hitokoto` / `nbnhhsh` / `vtb_quotation` 已落地，`mcfish` 已落地（部分）；公开只读的 B 站用户卡/视频信息、Steam 商店搜索、游戏王卡查/卡价、Minecraft 服务器状态、猫眼电影列表、月幕 Galgame 公开档案、原神玩家公开资料、合成 emoji 与动漫截图搜番也已落地。剩余文本型多需要外部内容源、AI 或平台事件。
3. **AI 类**：群聊总结、聊天触发概率、图像生成；都走宿主 `ctx.ai`，不把密钥写进项目代码。
4. **微信 / 钉钉 / 企微群管**：企业微信已接应用群踢人（`appchat/update`，仅限本应用创建的群聊）与成员列表（`appchat/get`）；钉钉与微信仍没有可直接映射的群成员动作，保持 `HBOT_GROUP_UNSUPPORTED`。后续先查平台 API 是否有成员级/群级动作，有则按同一契约补适配器；没有就不假装支持。
5. **明确不做的清单保持不变**：NSFW/涩图/牛鬼蛇神/骂人/约炮/任意代码执行。

## 8. 来源

- ZeroBot-Plugin README（分类、命令与优先级）：<https://github.com/FloatTech/ZeroBot-Plugin>
- Go Packages 的插件目录（v1.8.2 目录清单）：<https://pkg.go.dev/github.com/FloatTech/ZeroBot-Plugin/plugin@v1.8.2>
- HBot 功能包边界：`docs/10-plugin-model.md` §5
- HBot 群管矩阵：`docs/07-bot-runtime-blueprint.md` §3.7
- HBot 生命周期与功能包：`docs/27-bot-lifecycle.md` §17.6–§17.10、§17.21–§17.31







