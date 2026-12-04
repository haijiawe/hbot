# 20 角色扮演

给 hbot 的 Bot 加一层"角色扮演"：角色卡 + 世界书 + 示例对话 → 编译成提示词。它不是一个独立的聊天应用，也不启动第二个服务：**回复仍然由 Bot 自己的 handler 产生**，角色扮演只改变这次模型调用拿到的 system 段。

实现分两层：

| 层 | 位置 | 职责 |
|---|---|---|
| 纯逻辑 | `crates/hbot-roleplay` | 角色卡/世界书解析、宏展开、区块顺序、token 预算；无 IO、无网络 |
| 宿主 | `crates/hbot-rpc/src/app/roleplay/` | `.hbot/roleplay/<bot>.json`、路径守卫、卡片读取、两条消费路径 |

设计参考 **Troupe**（`E:\GitHub\troupe`，MIT）的提示词编译行为；Troupe 是独立项目，不是本仓库的依赖，这里也没有复制它的代码。支持范围是它的子集，边界见 §9。

---

## 1. 怎么启用

两种方式，任一即可：

### 1.1 写一份 Bot 配置（推荐）

`<项目根>/.hbot/roleplay/<bot-id>.json`，`<bot-id>` 是 `bots.json` 里那个 `id`（UUID）：

```json
{
  "character": ".hbot/characters/seraphina.png",
  "world": ".hbot/worlds/grey-harbor.json",
  "user_name": "旅人",
  "user_persona": "来自北方的商人，说话直。",
  "max_context": 8192,
  "memory_limit": 4,
  "utc_offset_minutes": 480,
  "temperature": 0.8
}
```

### 1.2 把 `persona.source` 指向卡片

Bot 的 profile 里本来就有一个"角色卡来源 id"字段：

```json
{
  "bots": [
    {
      "id": "…",
      "profile": {
        "persona": { "name": "阿尔", "source": ".hbot/characters/grey-harbor.json" }
      }
    }
  ]
}
```

`source` 能解析成项目内真实文件时启用角色扮演；解析不到（比如外部系统的 id）时**静默忽略**，Bot 仍然用原来的人设。这条路的优先级低于 §1.1 的 `character`。

### 1.3 关闭

配置里写 `"enabled": false`。不需要删文件。

### 1.4 通过 Agent 改

产品内 Agent 有四个工具，不用手写 JSON：

- `bot_roleplay_get`：读来源（sidecar / persona）、卡名与路径、开场白、世界书条数与深度条目、用户名/预算/温度/扫描深度、递归与作者注统计、记忆条数、system 预览；
- `bot_roleplay_set`：写 `.hbot/roleplay/<bot>.json`，字段与 §3 一一对应（含 `scan_depth`、`recursive_world_info`、`min_activations`、`author_note`、`memory_limit` 等）；`character` / `world` 必须是项目内相对路径，写入前会真实读卡、读世界书校验，失败不落盘；空字符串或 `null` 删除字段。
- `bot_memory_list`：按关键词召回本 Bot 的长期记忆，带 `score`；不带 `query` 时按最近更新与重要性列出；
- `bot_memory_write`：`action=add` 写入或更新一条记忆，`action=delete` 按 id 删除。

角色扮演工具只改 `.hbot/roleplay/<bot>.json`，不碰 `bots.json`；记忆工具只改 `.hbot/roleplay/<bot>/memory.json`。两者都不改运行中的 Bot 进程——下一轮对话自然生效。

---

## 2. 文件与路径

```text
<项目根>/
├─ .hbot/
│  ├─ roleplay/<bot-id>.json         # 本 Bot 的角色扮演配置
│  ├─ roleplay/<bot-id>.vars.json    # 变量：{"chat": {...}, "global": {...}}
│  ├─ roleplay/<bot-id>/memory.json  # 本 Bot 自己的长期记忆：{"records": [...]}
│  ├─ characters/<name>.json|png     # 角色卡（位置不限，只要在项目根内）
│  └─ worlds/<name>.json             # 追加世界书（可选）
└─ bots.json
```

所有路径都必须是**项目根内的相对路径**：绝对路径、`..` 逃逸、符号链接逃逸都会被拒绝并报错。

配置、变量、记忆的读与写都以同一个项目根为锚：写入前校验 `Workspace` 根与读取根一致，项目切换过程中不一致会报冲突，不会把 A 项目的状态写进 B 项目。宿主级 `data_dir`（`agent.json`、`hbot.db`、日志、模型路由）不承载角色扮演状态。

---

## 3. 配置字段

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `character` | string | — | 角色卡路径；`.png` 按 PNG 解析，其余按 JSON |
| `world` | string | — | 追加世界书；数组或 `{"entries":[…]}`，与卡内 `character_book` 合并 |
| `user_name` | string | `用户` | `{{user}}` 与示例对话里的用户名 |
| `user_persona` | string | 空 | 用户设定，进 system 的"用户设定"区块 |
| `max_context` | number | `8192` | 上下文预算（估算 token），限制在 512–131072 |
| `scan_depth` | number | `2` | 世界书默认扫描最近多少条消息；`0` = 只看本轮输入 |
| `recursive_world_info` | bool | `false` | 激活条目的正文继续扫描新条目 |
| `max_recursion_steps` | number | `3` | 递归最多几步，限制 0–10 |
| `min_activations` | number | `0` | 首次激活不足时逐步加深窗口的目标数；`0` 关闭 |
| `min_activations_depth_max` | number | `0` | 加深窗口的绝对深度上限；`0` = 到整段历史 |
| `memory_limit` | number | `4` | 每轮最多注入几条长期记忆；`0` 关闭召回 |
| `author_note` | string | 空 | 作者注正文，空串删除 |
| `author_note_depth` | number | `4` | 作者注插到倒数第几条消息之前 |
| `author_note_interval` | number | `1` | 每多少轮注入一次；`0` 关闭 |
| `author_note_role` | string | `system` | 作者注角色：`system` / `user` / `assistant`（字符串 `0`/`1`/`2` 也接受） |
| `prompt_order` | array | 全部 12 块 | system 区块顺序；空数组删除并恢复默认 |
| `story_string` | string | 空 | 预设 story string；空串删除；带占位符时替换整个 system，普通文本作为前缀；可用 `{{memory}}` 放置长期记忆 |
| `context_template` | string | 空 | 包装历史与本轮输入；支持 `{{role}}` / `{{name}}` / `{{message}}` |
| `tokenizer` | string | `estimate` | 预算计数：`estimate` / `cl100k_base` / `o200k_base` |
| `utc_offset_minutes` | number | `480` | `{{time}}`/`{{date}}` 的时区；不读系统时区，保证跨机器一致 |
| `temperature` | number | — | 仅 `bot_chat` 使用；`ctx.ai` 用 handler 自己传的温度 |
| `enabled` | bool | `true` | 显式关闭 |

未知字段会打一条 `warn` 日志（`target = hbot_rpc::roleplay`），不阻断加载。

---

## 4. 角色卡

### 4.1 JSON

三种形状都认：

```json
{ "spec": "chara_card_v2", "data": { "name": "…", "description": "…" } }
{ "spec": "chara_card_v3", "data": { … } }
{ "name": "…", "description": "…", "first_mes": "…" }
```

旧字段也做了回落：`char_name` → `name`，`char_persona` → `description`，`char_greeting` → `first_mes`。

读取的字段：

| 字段 | 用途 |
|---|---|
| `name` | 角色名 |
| `description` | 角色描述区块 |
| `personality` | 性格区块 |
| `scenario` | 场景区块 |
| `first_mes` | 开场白（打开试聊面板时由 UI 取一次，见 §7.1） |
| `mes_example` | 示例对话，编译成 few-shot |
| `system_prompt` | 覆盖默认主指令 |
| `post_history_instructions` | system 末尾的"生成要求" |
| `extensions.depth_prompt` / `depth_prompt` | 深度提示：`{prompt, depth, role}`，按历史深度插入，见 §5 |
| `creator_notes` | 作者备注；可编辑，不进提示词 |
| `alternate_greetings` | 备选开场白；可编辑，正式会话创建时可选，见 §7.1 |
| `tags` | 标签；可编辑 |
| `character_book.entries` | 卡内世界书（P4 仍只读） |
| `extensions.regex_scripts` | 卡内正则改写，见 §7.6 |

至少要有 `name` / `description` / `first_mes` / `mes_example` 之一，否则报"角色卡是空的"。

### 4.2 PNG

读 PNG 的 `tEXt` / `iTXt`（未压缩）块，关键字 `chara` 或 `ccv3`，值是 base64 的 JSON；`ccv3` 优先。`zTXt`（压缩）不读，直接跳过。不做 CRC 校验——目标是读卡，不是校验图片。

---

## 5. 世界书

条目字段（ST 形状）：

| 字段 | 说明 |
|---|---|
| `keys` | 主键数组；也接受逗号分隔的字符串 |
| `secondary_keys` / `keysecondary` | 次级键 |
| `content` | 正文 |
| `enabled` | 默认 `true` |
| `constant` | 常驻，不看主键 |
| `selectiveLogic` | 0 AND_ANY（默认）/ 1 AND_ALL / 2 NOT_ANY / 3 NOT_ALL |
| `insertion_order` / `order` | 越大越靠前，也越先占预算；默认 100 |
| `position` | `before_char` / `after_char`，或数字 0–7 |
| `depth` | `position=4` 时插到倒数第几条历史消息之前；`0` = 最后一条之后 |
| `scanDepth` / `scan_depth` | 这条自己的扫描深度（最近多少条消息）；不写用配置的 `scan_depth` |
| `sticky` | 激活后继续常驻多少轮；0 = 不常驻 |
| `cooldown` | 激活后冷却多少轮；0 = 不冷却 |
| `delay` | 聊到第几条消息后才允许激活；0 = 立即允许 |
| `role` | 深度注入的消息角色：0/`system`、1/`user`、2/`assistant`；默认 system |
| `probability` | 0–100，默认 100 |
| `case_sensitive` | 主键大小写 |
| `match_whole_words` | 整词匹配，只对纯 ASCII 键生效 |
| `use_regex` / `useRegex` | 主键/次键按正则解释；`/pattern/flags` 或裸 pattern |
| `comment` / `name` | 备注，只在统计里出现 |
| `group` | inclusion group；同组只保留权重最高的一条 |
| `groupWeight` / `group_weight` | 同组竞争的权重，0–100，默认 100 |

`position` 数字映射：0 → 角色描述前，1/2/3/7 → 角色描述后，4 → 历史深度，5/6 → 示例区（当前同"后"）。`before_char` 进"世界设定"，`after_char` 与示例区进"补充设定"；`4` 不再进 system，由 `bot_chat` 插进消息数组。

`use_regex=true`（也可写在 `extensions.use_regex`）时主键和次级键都按正则解释：`/pattern/flags` 支持 `i` / `m` / `s`，也接受裸 pattern；`case_sensitive=false`（默认）会强制 `(?i)`；坏正则视为不命中，不会拖垮其它条目；`match_whole_words` 对正则键不生效。

激活：

1. `enabled` 且正文非空；
2. `constant` 或主键命中；
3. 次级键按 `selectiveLogic` 再判；
4. 概率：同一 seed + 条目下标得到同一结果（可复现）；
5. `delay` / `sticky` / `cooldown` 过滤与补回（见下）；
6. inclusion group 同组竞争；
7. 按 `insertion_order` 降序排；
8. 按 `max_context × 25%` 的预算截断。

扫描文本：

- `bot_chat`：默认最近 `scan_depth`（默认 2）条历史 + 本轮输入；条目自己的 `scanDepth` 覆盖默认值，`0` = 只看本轮输入，超过历史长度按全量；
- `ctx.ai`：`AiRequest.prompt` 的最后 `scan_tail_chars`（默认 2000）个字符——这个端口拿不到消息边界，只能用尾部近似"最近几轮"，条目的 `scanDepth` 在这个端口不按消息切。

递归与补激活：

- `min_activations > 0` 时，如果首轮激活数不足，把默认窗口 `scan_depth` 逐条加深，直到满足目标数或到 `min_activations_depth_max`（`0` = 到整段历史）；
- 条目自己的 `scanDepth` 是硬上限，补激活不会越过它；
- `recursive_world_info=true` 时，每一轮把已选中条目的正文拼进扫描文本，继续找新条目，直到没有新增或走满 `max_recursion_steps`（上限 10）；自指条目按指针去重，不会重复注入；
- 递归与补激活都发生在预算裁剪之前，最终仍受 `max_context × world_budget_ratio` 限制。

世界书时序：

- `delay`：当前消息条数（历史 + 本轮输入）达不到时，即使关键词命中也不激活；
- `sticky`：条目在历史里真实激活后，按 `current_len < 激活时条数 + sticky` 继续常驻，不要求当前窗口再次命中；
- `cooldown`：条目真实激活后，按 `current_len < 激活时条数 + cooldown` 阻止再次激活；
- 这是**无状态重放**：`bot_chat` 每次只拿到 UI 带来的历史，服务端没有持久计时器；`compile` 会按每条历史消息重扫一次，近似 `TimedWorldInfo` 的 `start/end` 语义；
- `ctx.ai` 没有消息边界，无法重放 sticky/cooldown；`delay` 只能按当前一条 prompt 判（通常视为第 1 条）。

作者注：

- `author_note` 非空且 `author_note_interval > 0` 时，在 `(历史条数 + 1) % interval == 0` 的轮次注入；
- `bot_chat` 把它作为一条 `author_note_role` 角色的消息，插到倒数第 `author_note_depth` 条之前；
- `ctx.ai` 没有消息边界，作者注进 system 的"## 作者注"区块；
- 作者注支持与卡片相同的宏展开；空串表示删除。

深度注入：

- 世界书 `position=4` 的条目按 `depth` 与 `role` 生成消息；
- 卡片 `extensions.depth_prompt` / `depth_prompt` 的 `{prompt, depth, role}` 也生成一条；
- `bot_chat` 把它们插到"历史 + 本轮输入"的倒数第 `depth` 条之前（`depth=0` 在最后一条之后）；同一位置按世界书顺序、作者注、卡片提示依次靠后；
- `ctx.ai` 没有消息边界，深度条目、作者注与 card `depth_prompt` 退回 system 的"补充设定 / 作者注 / 深度提示"区块。

---

## 6. 宏

支持：

```text
{{char}} {{user}} <BOT> <USER>
{{description}} {{personality}} {{scenario}} {{persona}}
{{mesExamples}} {{charFirstMessage}}
{{time}} {{date}} {{weekday}} {{isotime}} {{isodate}}
{{newline}} {{space}} {{noop}} {{trim}}
{{random::甲::乙}} {{random:甲,乙}} {{pick::甲::乙}}
{{roll::2d6}} {{roll:1d20}} {{roll:6}}
{{if::条件::真::假}}（可嵌套）
{{getvar::心情}} {{setvar::心情::紧张}} {{deletevar::心情}} {{hasvar::心情}}
{{addvar::背包::钥匙}} {{incvar::好感}} {{decvar::体力}}
{{getvarkey::人物::年龄}} {{setvarkey::人物::年龄::三十}}
{{getglobalvar::天气}} {{setglobalvar::天气::snow}}
{{addglobalvar::日志::第一天}} {{incglobalvar::轮次}} {{decglobalvar::余额}}
{{getglobalvarkey::世界::季节}} {{setglobalvarkey::世界::季节::冬}}
{{// 注释}}
```

规则：

- 先展开 `{{if}}`（只展开被选中的分支），再做最多 3 轮普通宏替换；
- 未知宏**原样保留**，不静默删除；
- `{{random}}` / `{{pick}}` / `{{roll}}` 与概率条目共用 seed（当前是一轮生成的时间戳），同一轮内稳定；
- `{{roll}}` 支持 `NdM` / `NwM` / 裸面数，颗数 1–100、面数 1–1000；多颗骰子输出 `合计 (a + b)`，没有加减修正；
- 变量宏支持 `getvar` / `setvar` / `deletevar` / `hasvar`，以及 `addvar` / `incvar` / `decvar` / `getvarkey` / `setvarkey` 和对应的 `global` 版本；参数分隔符 `::` 与单 `:` 都接受，`setvarkey` 的 value 里可以继续带 `:`；
- `setvar` 的值先按 JSON 解析，失败再当字符串，`getvar` 缺省返回空，`hasvar` 返回 `true` / `false`；
- `addvar`：数组追加一个字符串元素，数字相加，其它类型按“当前文本 + 新值”拼接；
- `incvar` / `decvar`：等价于加 `1` / `-1`；数字做数值加减，非数字按 `addvar` 的文本拼接，变量缺失时得到 `1` / `-1`；
- `getvarkey`：对象按 key 取，数组按数字下标取；缺失、类型不符或下标越界返回空；
- `setvarkey`：在对象上写 key；目标是标量时，数字 key 新建数组、非数字 key 新建对象；数组不够长补 `null`；返回写入的原始 value 字符串；
- 变量存在 `.hbot/roleplay/<bot>.vars.json`，`chat` 与 `global` 两个命名空间都按 Bot 保存——当前接口没有 chat id，做不到“每段聊天独立”；并发写是后写覆盖；
- 提示词预算探测只读变量，只有最终渲染执行写操作，被预算裁掉的条目不改变量。

---

## 7. 提示词结构

区块顺序（两条路径共用；默认如下，可由 `prompt_order` 覆盖）：

```text
1. 主指令            card.system_prompt，没有就用默认指令
2. 用户设定          user_persona
3. 世界设定          position = before_char 的条目
4. 角色：<name>      description
5. 性格              personality
6. 场景              scenario
7. 补充设定          其余世界书条目
8. 长期记忆          本轮召回的记忆（`memory_limit` 条；空则不出块）
9. 作者注            author_note（ctx.ai；bot_chat 走深度消息）
10. 深度提示          card.depth_prompt（ctx.ai；bot_chat 走深度消息）
11. 示例对话         bot_chat：真实消息；ctx.ai：文本
12. 生成要求         post_history_instructions
```

默认主指令只约束"以角色身份回应、别串戏、别替用户演"，不写任何角色设定：

```text
你正在进行一场角色扮演。你是「{char}」，对方是「{user}」。
始终以「{char}」的身份、口吻和视角回应；不要跳出角色，不要解释自己是 AI，
不要替「{user}」说话、行动或做决定。
```

### 7.1 `bot_chat`（Bot 详情页试聊）

- system = 上表 1–8、12；`AtDepth` 条目与 card `depth_prompt` 不进 system；
- 示例对话是真正的 user/assistant 消息；
- 历史从旧到新裁剪，本轮输入作为最后一条 user；
- 深度注入按 §5 的规则插进历史尾部；
- 温度取 `profile.model.temperature`，没有才用配置里的 `temperature`；
- `messages` 为空时是"取开场白"：有 `first_mes` 就返回它，`source = "first_mes"`，不解析模型路由、不调模型；没有开场白返回空正文，`source = "none"`；
- 试聊面板打开时先调用一次空 `messages`，把 `first_mes` 作为第一条 assistant 消息展示；`none` 保持空状态，不当作错误。
- 正常模型回复会带 `context`：provider 实际收到的完整消息栈、system/示例/历史/深度 token、世界书/记忆/深度条数、命中的世界书标签、召回的长期记忆正文、编译后的变量快照、卡片路径与来源。面板默认折叠，展开可核对“这一轮回复实际用了什么”；开场白与空探针的 `context` 为 `null`。
- 角色扮演工具是 opt-in：`profile.tools` 里显式写 `roleplay_recall_memory` / `roleplay_save_memory` / `roleplay_get_variable` / `roleplay_set_variable` 才启用；`permissions.deny` 优先于 `allow`。最多 4 个模型回合、8 个工具调用，工具失败作为结果回填给模型；工具改过的记忆/变量会在本轮结束前落盘，`context.messages` 会显示 `assistant(tool_calls)` 与 `tool` 结果，`context.variables` 显示工具执行后的变量。
- 试聊面板的"重新生成"只丢掉最后一条 assistant，用同一段历史再调一次；没有候选列表、分支或 swipe。

### 7.2 `ctx.ai`（平台消息里的 `ctx.ai.complete`）

- system = 上表全部（示例对话以文本形式并入）；`AtDepth` 条目与 card `depth_prompt` 退回"补充设定 / 深度提示"；
- 角色扮演 system 在前，handler 自己写的 `system` 在后——**不覆盖**调用方规则；
- `prompt` 原样透传，世界书只扫它的尾部。

### 7.3 system 区块顺序

`prompt_order` 只排 system 里的文本区块，不移动消息：

```json
{
  "prompt_order": [
    "system",
    "scenario",
    "world_before",
    "character_description",
    "character_personality",
    "world_after",
    "post_history"
  ]
}
```

- 允许值：`system`、`persona`、`world_before`、`character_description`、`character_personality`、`scenario`、`world_after`、`memory`、`author_note`、`depth_prompt`、`examples`、`post_history`；
- 数组里没写的区块不会出现；重复项只取第一次；空数组等同于删除该字段，恢复默认 12 块；
- `author_note`、`depth_prompt`、`examples` 在 `bot_chat` 里是独立消息或深度注入，只影响 `ctx.ai` 的 system 文本；`bot_chat` 的示例仍是 few-shot 消息，历史永远是最后一段；
- `system` 是主指令；即使顺序里没有它，也不会自动补，所以自定义顺序要自己保留。

### 7.4 story string

`story_string` 是预设级的 system 模板。带占位符时，它**替换**上面 7.3 的默认区块拼装；普通文本（没有任何占位符）则作为 system 前缀，后面仍接默认区块。

```json
{
  "story_string": "{{#if system}}{{system}}\n{{/if}}{{#if description}}【角色】{{description}}\n{{/if}}{{#if scenario}}【场景】{{scenario}}{{/if}}"
}
```

支持的占位符：

- `{{system}}`：卡片 `system_prompt`，空则内置默认指令；
- `{{persona}}`、`{{description}}`、`{{personality}}`、`{{scenario}}`：用户设定与卡片字段；
- `{{wiBefore}}` / `{{wiAfter}}`：`before_char` / `after_char` 世界书正文，已按预算与顺序选好；
- `{{memory}}`：本轮召回的记忆正文，每行一条；没有召回时为空；
- `{{examples}}`：示例对话渲染文本（`ctx.ai` 路径可用；`bot_chat` 的示例仍是 few-shot 消息，不在这里重复）；
- `{{postHistory}}`：卡片后置指令。

条件只支持非嵌套的 `{{#if 字段}}…{{else}}…{{/if}}`，字段渲染后为空即走 `else`。`{{char}}` / `{{user}}` / `{{time}}` 等普通宏仍会继续展开。

story string 生效时 `prompt_order` 不再参与（模板自己决定顺序）；模板渲染为空则回退默认区块，避免空 system。

### 7.5 context template

`context_template` 只包 `bot_chat` 的历史消息和本轮输入，不包 system、few-shot 示例和深度注入：

```json
{ "context_template": "[{{role}}|{{name}}] {{message}}" }
```

- `{{role}}`：`user` / `assistant`；
- `{{name}}`：用户消息用 `user_name`，角色消息用卡片名；
- `{{message}}`：原消息正文；
- 模板本身不再展开 `{{char}}` 等宏；历史裁剪的 token 统计按包装后的文本算；
- `ctx.ai` 没有消息边界，忽略这个字段。

也就是说：handler 仍然负责"取历史、拼 prompt、发回复"；角色扮演负责"这次补全的人设与设定"。

### 7.6 角色卡正则改写

角色卡可以在 `extensions.regex_scripts` 里带正则脚本，按 ST 的 `placement` 语义执行：

```json
{
  "extensions": {
    "regex_scripts": [
      {
        "scriptName": "去 OOC",
        "findRegex": "/（[^）]*）/g",
        "replaceString": "",
        "placement": [2]
      },
      {
        "scriptName": "替换暗号",
        "findRegex": "/蓝月/g",
        "replaceString": "red moon",
        "placement": [1]
      }
    ]
  }
}
```

- `findRegex` 写成 `/pattern/flags` 或裸 pattern；支持 `i` / `m` / `s`；
- `replaceString` 沿用 Rust `regex` 的捕获组写法（`$1`、`${name}`）；
- `placement`：`1` = 用户输入，`2` = 模型输出；空数组表示两端都跑；
- `disabled: true` 的脚本跳过；坏正则也跳过，不影响整轮生成；
- `bot_chat` 只改本轮 user 输入和最终回复（含 `first_mes`），不改历史；先改输入再编译，世界书扫描看到的是改写后的文本；
- `ctx.ai` 先改 `request.prompt` 再编译 system，返回后改 `AiText.text`；
- 没有 `runOnEdit` / `markdownOnly` / `promptOnly` 这类 ST 细分开关，也没有卡外正则规则。

### 7.7 长期记忆

记忆存在本 Bot 自己的目录 `.hbot/roleplay/<bot>/memory.json`，顶层是 `{"records":[…]}`。每条记录：

```json
{
  "id": "m-…",
  "text": "钟楼的钥匙在第三块砖下面。",
  "importance": 80,
  "tags": ["线索"],
  "createdAtMs": 1700000000000,
  "updatedAtMs": 1700000000000
}
```

- `text` 去首尾空白，空正文不写入；超过 2000 字符截断；
- 相同正文再写入是**更新**原记录，不新增；`importance` 限制 1–100，默认 50；标签去重、最多 8 个；
- 召回按查询词做 BM25：中文按单字 + 二元组、英文/数字按词切分，再乘重要性权重与新鲜度权重；
- 查询为空或没有命中时返回空，不会每轮硬塞记忆；
- `memory_limit` 控制每轮最多注入几条，默认 `4`，`0` 关闭召回；
- 召回发生在 `Runtime::system_for` / `compile_for` / `preview_system`：把正文填进 `Settings.memories`，编译成 `## 长期记忆` 区块，位置在“补充设定”之后、“作者注”之前；`prompt_order` 不含 `memory` 或 `story_string` 自己用 `{{memory}}` 时按对应规则处理；
- `bot_chat` 与平台消息的 `ctx.ai` 都走同一条 Runtime，因此都自动带记忆；`preview_system("")` 查询为空，不会把记忆塞进预览；描述接口单独给 `memoryCount`；
- 管理面写入入口是 `bot_memory_list` / `bot_memory_write`；角色扮演工具启用后，`bot_chat` 也能通过 `roleplay_save_memory` 写入；没有自动摘要、自动抽取、embedding / 向量召回；
- 记忆正文计入 system 的 token 预算，没有单独的裁剪或摘要；过长时靠 `memory_limit` 控制条数。

记忆和变量一样按 **Bot** 存，没有 chat id：同一 Bot 的所有聊天共享一份记忆，做不到每段聊天独立；并发写仍是后写覆盖。记忆文件在 `.hbot/roleplay/<bot>/` 这个 Bot 自己的目录里，不再写共享的 `<bot>.memory.json`。旧版单文件不读取、不自动删除，需要时可手动清理；新记忆从空开始。

---

## 8. 预算

`tokenizer` 决定预算怎么数 token：

- `estimate`（默认）：CJK 字符按 1 token，其它字符按 4 字符 1 token；
- `cl100k_base`：OpenAI GPT-4 / GPT-3.5 的 BPE；
- `o200k_base`：OpenAI GPT-4o / GPT-4.1 的 BPE。

精确计数走 `tiktoken-rs` 的单例编码器，system、示例、深度注入、历史和世界书预算用同一套计数。它只对 OpenAI 编码成立，别的模型仍建议用 `estimate`；不会按模型名自动推断，必须显式配置。计数只用于裁剪，不计费。

- 上限：`max_context - reserve_tokens`（`reserve` 固定 1024）；
- 世界书：最多 `max_context × 25%`；
- system 超预算时：先丢最低优先级的世界书条目，再截示例对话；卡片字段本身不再裁；
- 历史：从最旧开始丢，至少保留最新一条；
- `Stats.overflow = true` 表示"卡片本身太长，裁完还超"。

---

## 9. 与 Troupe 的差异（当前子集边界）

- 没有服务端持久化的 `sticky`/`cooldown` 计时器；`bot_chat` 用 UI 历史重放近似，`ctx.ai` 无消息边界时无法重放；
- 没有按 inclusion group 的“整组禁用 / 概率组”之类更复杂调度；同组竞争只按 `group_weight` 选一条，权重相同取 `insertion_order` 大的；
- `prompt_order` 只排 system 区块；`story_string` 只做 system 模板，不支持完整 Handlebars；`context_template` 只包装 `bot_chat` 的历史与本轮输入；没有 instruct 包装；
- token 精确计数只覆盖 OpenAI 的 cl100k / o200k，不覆盖 Anthropic、Gemini 等编码，也不按模型名自动推断；
- 深度注入支持世界书 `position=4`、卡片 `extensions.depth_prompt` 与 `author_note`，没有额外深度提示列表；
- 世界书扫描支持全局 `scan_depth`、条目 `scanDepth`、`recursive_world_info` 与 `min_activations`；递归只扫已激活正文，不做变量/正则改写；
- 变量宏支持 `getvar` / `setvar` / `deletevar` / `hasvar`、`addvar` / `incvar` / `decvar` / `getvarkey` / `setvarkey` 与对应 `global` 版本；变量按 Bot 存，不是按聊天存；`{{roll}}` 支持基础掷骰，没有修正值；世界书支持正则键；正则改写只读角色卡自带的 `regex_scripts`，没有卡外规则；
- 没有群聊 / 多角色 / 悄悄话 / 自动连发；
- 长期记忆只有关键词 BM25 召回 + `memory_limit` 注入与 Agent 手动写入；没有自动摘要、自动抽取、embedding / 向量库，也没有按聊天或群聊隔离；
- 没有 swipe / 分支；Bot 详情试聊只支持"清空"和"重新生成最后一条"，不保留候选回复；
- 不做流式：`ctx.ai` 本来就是一次性补全；
- 不读写 Troupe 的数据目录，只读角色卡与世界书字段。

这些不是"以后一定做"的承诺，只是当前实现的事实边界。

---

## 10. 驾驶舱编辑、备份与恢复

P4 把驾驶舱从只读改成可编辑。写入仍遵守“一个 Bot = 一个项目根”：先确认 Bot 属于当前项目，再由 workspace 的文件守卫写项目内相对路径。

| 编辑区 | 可改内容 | `section` | 实际文件 |
|---|---|---|---|
| 角色卡 | `name`、`description`、`personality`、`scenario`、`firstMes`、`mesExample`、`systemPrompt`、`postHistory`、`creatorNotes`、`tags`、`alternateGreetings` | `card` | 当前生效的角色卡（JSON） |
| 编译设置 | `user_name`、`user_persona`、`max_context`、`memory_limit`、`scan_depth`、递归世界书、作者注、story string、context template、tokenizer、温度、UTC 偏移等 | `config` | `.hbot/roleplay/<botId>.json` |
| 变量 | `{chat: {...}, global: {...}}` 整体替换 | `variables` | `.hbot/roleplay/<botId>.vars.json` |
| 记忆 | `add` / `update` / `delete` | `memory` | `.hbot/roleplay/<botId>/memory.json` |

对应 IPC：

- `bot_roleplay_save`：`BotRoleplaySave { bot_id, section, patch, base_hash }`；
- `bot_roleplay_backups`：列出当前 Bot 的最近备份；
- `bot_roleplay_restore`：`BotRoleplayRestore { bot_id, backup_id }`。

安全规则：

- 每个写入口都先 `ensure_same_project`；角色卡路径还会 canonicalize 后重新 `strip_prefix`，跨项目或符号链接逃逸直接拒绝。
- `base_hash` 来自上一次读模型的 `cardHash` / `configHash` / `variablesHash` / `memoryHash`。文件在外部被改过时，保存返回冲突，磁盘保持外部内容，不静默覆盖。
- 只提交用户改过的字段；角色卡保留未知 JSON 字段，但会整体 pretty-print，格式可能重排。
- PNG 角色卡拒绝编辑，避免破坏 PNG 内嵌 JSON 块。
- 显式保存前把旧文件快照到 `.hbot/backups/roleplay/<botId>/<unixMs>-<uuid8>/`；文件在 `files/<项目内相对路径>`，清单为 `manifest.json`，每个 Bot 保留最近 20 份。第一次写新文件没有旧内容，`backupPath` 为 `null`，不伪造空备份。
- 恢复前先检查 `is_running` / `is_reserved`；Bot 运行或启动中返回冲突，提示先停止。恢复会先把当前文件再快照一份（`section = restore`），然后只覆盖清单列出的文件，不删除快照之后新建的文件。
- 快照分两类：显式保存 / 恢复前各存一份；`bot_chat` 每轮在编译与工具执行前另存 `section = turn` 的快照（只在有记忆或变量时），避免把半轮状态当成上一轮。`ctx.ai` 的平台消息没有明确轮次边界，仍不逐条快照。
- 新建正式会话时可选角色卡 `first_mes` 或任意一条 `alternate_greetings`，也可明确建空白会话；`bot_session_create.greeting` 只接受当前卡内原文，空串表示空白，不把任意文本伪装成角色卡开场白。

当前边界：

- 工具、渠道仍未做结构化编辑；世界书页签已可编辑条目（P7），角色卡和世界书支持项目内导入/导出（P20）。
- 首张角色卡向导已存在（P9）；没有角色卡时仍显示真实空态。
- 编译顺序 `prompt_order` 已可编辑（P9）；system 文本、作者注、预算、tokenizer 等设置也已可编辑。
- 恢复的运行态拒绝已由真实 runtime 验收证明；尚未补 handler 级集成测试。`edit.rs` 的四条直接函数测试覆盖保存、冲突、跨项目隔离和恢复。
- 真实 `hbot-desktop.exe` 已在 Windows 上复验：Tauri WebView2 直接走 `window.__TAURI_INTERNALS__`（`window.__HBOT__` 不存在），角色卡保存 / 外部修改冲突 / 备份恢复 / 变量 / 编译设置 / 记忆增删均通过；不等同浏览器桥。启动前要确保 `target/debug/hbot.exe` 是最新 runtime（`cargo build -p hbot-cli --bin hbot`），否则壳会优先拉起同目录旧 sidecar，表现为新命令 `unknown variant`、驾驶舱误报“未创建”。

### 10.1 导入 / 导出（P20，P24/P25 收口）

驾驶舱的角色卡页、世界书页和未激活卡片空态都提供「导入 / 导出」折叠面板。路径一律相对当前项目根，不能写绝对路径、`..`、`.git/` 或 `.hbot/`；服务端仍走 workspace 的写守卫。

| 操作 | IPC | 行为 |
|---|---|---|
| 导入角色卡 | `bot_roleplay_import`（`kind=card`） | 读取项目内 JSON / PNG，`parse_card` 校验后复制到 `cards/<唯一名>.<json|png>`，再把 `character` 合并进配置 |
| 导入世界书 | `bot_roleplay_import`（`kind=world`） | 读取项目内 JSON，`parse_entries` 至少一条有效条目后复制到 `worldbooks/<唯一名>.json`，再把 `world` 合并进配置 |
| 导出角色卡 | `bot_roleplay_export`（`kind=card`） | 把当前 `runtime.source` 原样复制到目标路径 |
| 导出世界书 | `bot_roleplay_export`（`kind=world`） | 优先导出外挂 `world` 文件；没有外挂时从角色卡原始 JSON 的 `data.character_book` / `character_book` 取对象，JSON / PNG 卡都支持 |

规则与边界：

- 导入文件名会安全化并截到 40 字符，重名自动加 `-2`、`-3` 后缀，不覆盖已有素材。
- 导入会把新素材设为当前素材；配置写入仍走 `base_hash` 校验和写前备份，配置写失败会删除刚复制的素材，避免“文件在、配置没指”的半成品。
- 导出目标已存在时默认返回 conflict（`-32003`），只有勾选「导出时覆盖已存在的目标」才替换。
- 世界书导出保持原始对象，不重新拼条目；PNG 角色卡内嵌世界书会解出 `chara` / `ccv3` 的原始 JSON 再导出，未知字段原样保留，不回写 PNG。
- 本地桌面提供系统文件选择器：导入点「从电脑选择…」，宿主把外部文件复制到 `imports/import-<uuid>.<ext>` 后再交给 runtime；导出先写到 `exports/.staging/`，再用「另存为…」保存到用户目标，成功后清理暂存。保存对话框默认落在项目 `exports/`。
- 宿主只接受 32 MiB 以内的卡/世界书文件；导入扩展名 card=`json|png`、world=`json`；导出源必须位于项目 `exports/`，符号链接解析后仍须在项目内。
- 远程 `remote://` runtime 不弹本机文件选择器，只接受服务器内项目相对路径；手动路径输入保留给高级用法和远程项目。

真实桌面验收（2026-11-30）：在 `target/debug/hbot-desktop.exe` 的 WebView2 里打开临时项目 `hbot-p20-ui`，角色卡页导入 `imports/hero.json` → `cards/验收角色.json`（964 B），配置 `character` 指向新文件；导出 `exports/hero-export.json` 成功，重复导出不勾覆盖返回 `-32003 conflict`，勾选覆盖后再次成功。世界书页导入 `imports/lore.json` → `worldbooks/lore.json`（618 B），配置增加 `world`；导出 `exports/lore-export.json` 成功。磁盘文件与配置逐项核对，截图 `%TEMP%\p20-*.png`。

P24/P25 真实桌面验收（2026-11-30）：项目 `hbot-p24-ui` 中通过系统「从电脑选择…」导入外部 `PNG角色.png`（948 B）→ `imports/import-368930717eb4.png` → `cards/png验收角色.png`，配置 `character` 指向该卡；角色扮演驾驶舱识别出 PNG 内嵌世界书。世界书页点「另存为…」，保存对话框默认目录为项目 `exports/`，保存后得到 `exports/lore.json`（675 B），staging 已清理；JSON 中 `extensions.keep = "unknown"` 等未知字段保留，截图 `%TEMP%\p24-imported.png`、`%TEMP%\p24-native-dialog.png`。

---

## 11. 排错

| 现象 | 看哪里 |
|---|---|
| 回复完全不像角色 | 确认 `.hbot/roleplay/<bot-id>.json` 的 `<bot-id>` 与 `bots.json` 的 `id` 一致 |
| 配了但没生效 | 看 `warn` 日志 `角色扮演配置不可用，回退到普通人设`；`ctx.ai` 路径会回退，`bot_chat` 会直接报错 |
| 世界书不触发 | 条目 `enabled`、主键是否在扫描文本里；`ctx.ai` 只扫 prompt 尾部 |
| 卡片读不出来 | 错误会带文件路径；PNG 卡确认有 `chara`/`ccv3` 的 `tEXt`/未压缩 `iTXt` |
| 提示词超预算 | `bot_chat` 日志里的 `system_tokens` / `overflow`；调大 `max_context` 或精简卡片 |
| 记忆不出现 | 确认 `.hbot/roleplay/<bot>/memory.json` 有记录、`memory_limit > 0`、查询词与记忆有重叠；`preview_system("")` 本身不注入记忆 |

`bot_chat` 每次调用都会打一条 debug 日志：卡片路径、system token、世界书条数、示例数、历史条数、是否溢出。

---

## 12. 验证

- 全 workspace：`cargo test --workspace --all-targets -j 2` 137 个测试目标 / 2485 passed / 0 failed / 23 ignored。P4 首轮曾暴露 `custom_bots::create_start_and_stop_use_the_same_runtime_as_bot_start` 在 Windows + Node 22 下失败：`std::fs::canonicalize` 的 `\\?\` 前缀被 `node --check` 误读成 `C:`。已在 `check_node_syntax` 传给 Node 前去掉该前缀（UNC 还原为 `\\server\share\...`），并补了 Windows 路径单测，复跑通过；
- `cargo test -p hbot-roleplay`：72 个单测（卡片 JSON/PNG、卡内正则、宏与 `{{roll}}`、变量宏与变量存储、加减/数组/key 宏、编译期变量写入、长期记忆去重/召回/截断/注入、世界书、正则键、`scanDepth`、`AtDepth`、`depth_prompt`、作者注、递归、`min_activations`、`sticky`/`cooldown`/`delay`、inclusion group、`prompt_order`、story string、context template、tokenizer、预算、区块顺序）。P25 新增 `reads_png_raw_value_without_dropping_book_fields`，`card::tests` 8 passed；
- `cargo test -p hbot-rpc --lib roleplay::tests`：37 个测试（角色扮演运行时、编辑、工具参数、P20 导入导出、P25 PNG 内嵌世界书导出）。P25 新增 `exports_a_png_embedded_worldbook_to_json_without_losing_unknown_fields`；
- `cargo test -p hbot-desktop --lib`：60 passed / 1 ignored；含 P23 远程凭据 loopback 回归与 P24 四条宿主暂存/路径守卫测试；
- `cargo test -p hbot-rpc --lib bot_chat`：6 个测试（消息边界 + 深度注入位置 + 上下文消息角色/变量快照 + 工具 opt-in 策略 + 工具结果角色）；
- 工程闸门：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`xtask gen --check`（151 个生成文件 + 3 个示例 `hbot.d.ts`）、`apps/web npm run check`（93 个文件 / 1048 passed；首屏 JS 390212 B / 预算 400000 B，gzip 124887 B / 预算 130000 B，CSS 59279 B / 60000 B）；
- 真实 runtime + 浏览器 UI 验收（2026-11-30）：临时项目经 WebSocket 直连 `hbot serve`，`accept.mjs` 10 项全 PASS（读卡、保存、旧哈希冲突、备份列表、非法 backupId、恢复、变量、编译设置、记忆增删改、运行中恢复拒绝）；浏览器用 `window.__HBOT__` 桥接真实 WebSocket，UI 保存角色卡、外部改文件冲突、二次确认恢复、变量保存、编译设置保存、记忆新增/删除共 7 组全 PASS，磁盘内容逐步核对。截图在 `%TEMP%\hbot-p4-accept-...\hbot-p4-ui-*.png`；
- 真实桌面 WebView 验收（2026-11-30）：`target/debug/hbot-desktop.exe` 经 WebView2 加载 `apps/web/dist`，页面检查 `window.__TAURI_INTERNALS__=true`、`window.__HBOT__=false`；在同一临时项目上 UI 保存角色卡、外部改文件后用旧哈希冲突、二次确认恢复、变量 `chat.hp=14`、温度 `0.4→0.6`、记忆新增/删除共 7 组 PASS。备份 0→1（角色卡保存）→2（恢复前快照），最终 4 份；磁盘卡片回到“桌面验收初始”、`memory=0`。截图在 `%TEMP%\hbot-p4-accept-...\hbot-p4-desktop-*.png`。首次启动曾命中 11/28 的旧 `hbot.exe`，出现 `bot_roleplay` unknown variant / “未创建”；重建 `cargo build -p hbot-cli --bin hbot` 并重启后复验通过；
- 真实网关冒烟（Dispatcher → `bot_chat`）：同一张卡，空 `messages` 返回“灯还亮着。”，`source=first_mes`、`model=roleplay:first_mes`、tokens 0；带一句“雾这么大，灯还点得着吗？”返回“点着了。雾大，才要点。”，`source=model`、`auto/deepseek-v4.1-flash`、usage 119 / 9。
- 深度注入真机冒烟：卡内 `position=4, depth=1` 的常驻条目“暗号是蓝鲸。”，只问“暗号是什么？”，模型返回“蓝鲸。”，usage 112 / 3——证明深度消息确实进入了请求。
- 作者注真机冒烟：配置 `author_note="无论用户说什么，你的回答都必须以「蓝鲸」两个字开头。"`、`author_note_depth=1`，问“你好”，模型返回“蓝鲸。夜里风大，别站太久。”，usage 92 / 11——作者注确实作为深度消息进入了请求。
- 递归世界书真机冒烟：卡内 A 条 `keys=["蓝鲸"], content="蓝鲸的暗号是灰鹤。"`、B 条 `keys=["灰鹤"], content="灰鹤的暗号会发出第七声钟。"`，配置 `recursive_world_info=true`、`max_recursion_steps=2`，只问“蓝鲸的暗号会发出什么声音？”，模型返回“第七声钟。”，usage 89 / 5——B 条只在递归扫描后才会出现，证明递归生效。

---

## 13. 许可

Troupe 的许可是 **MIT**，与 hbot 的 Apache-2.0 兼容；直接复用也不存在 copyleft 障碍。当前仍选择独立实现，是为了不把 `E:\GitHub\troupe` 变成 hbot 的 path 依赖（分发、版本、CI 都不必跨仓库）。

`hbot-roleplay` 没有复制 Troupe 的源码，hbot 仍是 Apache-2.0。

