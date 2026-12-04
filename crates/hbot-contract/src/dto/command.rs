//! [`Command`]：UI → 核心的唯一入口。
//!
//! 线格式：`"type"` 是变体名的 snake_case（`app_info`、`file_write`），
//! 字段一律 camelCase（`sessionId`、`baseHash`、`acceptHunks`）。
//!
//! 每个命令的 `data` 形状见 [`super`] 的"命令 → data"表；`Command` 与
//! [`super::Event`] 都不在这两个文件之外定义（唯一真源）。

use hbot_core::{
    ApprovalDecision, ApprovalId, BotId, ConversationId, EditId, JobId, SearchId, SessionId,
};
use serde::{Deserialize, Serialize};

use super::{AgentSessionCursor, DebugBreakpoint, StepKind};
use crate::dto::common::EvaluationCaseView;

/// UI 发往核心的一条命令。
///
/// 唯一入口是 `dispatch(command) -> Response`（桌面走 Tauri 命令，后台走
/// JSON-RPC 2.0 的 `dispatch` 方法）；不存在第二条通道。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    /// 应用信息：版本、平台、数据目录（启动时第一条命令）。
    AppInfo,

    /// 打开一个项目目录（校验 `hbot.json`、建 DB、起文件监听）。
    ProjectOpen {
        /// 项目根目录绝对路径。
        path: String,
    },

    /// 新建一个项目（写脚手架、登记到 `projects` 表、切到新项目）。
    ///
    /// 目标目录可以不存在（连父目录一起建），也可以是**空**目录；已存在且非空时
    /// 回 `-32003 conflict` —— 本项目从不覆盖用户文件（`hbot_code::manifest::scaffold`
    /// 的 `scaffold_never_overwrites` 保证这一点）。成功后后续 `file_list` /
    /// `file_read` 直接可用：workspace 已经切到新项目。
    ProjectCreate {
        /// 新项目根目录路径（绝对路径；不存在时自动创建）。
        path: String,
        /// 展示名，写进 `hbot.json` 的 `name`；空字符串回 `-32002`。
        name: String,
        /// 模板 id（`chat` / `agent` / `workflow` 等）；缺省为标准脚手架。
        ///
        /// 未知 id 回 `-32002`，不会静默退回默认模板。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        template: Option<String>,
        /// Bot 类型 preset id（`community-admin` / `support-kb` 等）；与 `template` 互斥。
        ///
        /// preset 是基础模板 + 功能包 bundle + 能力声明 + 人设的组合层；未知 id 回 `-32002`。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preset: Option<String>,
    },

    /// 连接一个已经在另一台机器（或本机另一个进程）上运行的 `hbot serve` runtime。
    ///
    /// 与 [`Command::ProjectOpen`] 的区别：不 spawn 子进程、不读本地项目目录，只建立
    /// WebSocket + token 认证。服务端必须由操作者先启动，并显式允许远程/反向代理
    /// （`--bind` / `--allow-remote`；本仓库的 `serve` 不内置 TLS）。
    ProjectConnectRemote {
        /// `ws://` / `wss://` 地址；也接受 `http(s)://` 并自动换成 `ws(s)://`。
        url: String,
        /// `hbot serve` 的访问 token（`HBOT_TOKEN`）。
        token: String,
    },

    /// 列宿主目录（一层），供「打开项目 / 新建项目」的目录选择器用。
    ///
    /// 与 [`Command::FileList`] 的区别是**不经过 workspace**：选项目的时候还没有项目，
    /// 而 `file_list` 的路径守卫只在项目根内放行。所以这条命令接受任意绝对路径
    /// （`path` 为 `null` / 空串时返回起点列表：家目录与当前工作目录），
    /// 只读目录项、不读内容、不递归，也不枚举盘符。
    DirList {
        /// 绝对路径；`None` / 空串表示「起点」。
        #[serde(default)]
        path: Option<String>,
    },

    /// 向 Agent 会话发送一条用户消息。
    ///
    /// `sessionId` 为 `null` / 缺省时表示"新建一个会话并用它"：核心用
    /// [`IdGenerator`](hbot_core::ports::IdGenerator) 分配 ID，并在 `data.sessionId`
    /// 里返回，UI 后续消息带同一个 ID 就能接上同一段上下文。
    AgentSend {
        /// Agent 会话 ID；`None` 表示新建会话。
        #[serde(default)]
        session_id: Option<SessionId>,
        /// 用户输入。
        text: String,
    },

    /// 取消当前 turn（贯穿 provider / 工具 / 命令）。
    AgentCancel {
        /// Agent 会话 ID。
        session_id: SessionId,
    },

    /// 列出当前项目最近的 Agent 会话（落盘在 `.hbot/agent_sessions/`）。
    AgentSessions,

    /// 按游标翻会话列表；`cursor` 来自上一页最后一行的 `updatedAt` + `sessionId`。
    ///
    /// `agent_sessions` 仍是默认第一页，给旧 UI 用；这个命令只给需要翻页的
    /// 宿主用，不改旧命令的返回形状。
    AgentSessionsPage {
        /// 上一页最后一行的游标；`None` 表示第一页。
        #[serde(default)]
        cursor: Option<AgentSessionCursor>,
        /// 本页条数；缺省 `SESSION_LIST_LIMIT`，超过也按上限截断。
        #[serde(default)]
        limit: Option<u32>,
    },

    /// 按条数/天数清理旧会话文件；`dryRun` 缺省为 `true`，只有显式传 `false`
    /// 才真正删除。正在跑回合的会话会被跳过，不会为了清理取消它。
    AgentSessionsPrune {
        /// 只保留最近多少条；与 `maxAgeDays` 至少给一个。
        #[serde(default)]
        max_count: Option<u32>,
        /// 只保留最近多少天；与 `maxCount` 至少给一个。
        #[serde(default)]
        max_age_days: Option<u32>,
        /// 缺省 `true`：只返回会删哪些，不落删。
        #[serde(default)]
        dry_run: Option<bool>,
    },

    /// 回放一个已经落盘的会话；切回后继续 `agent_send` 会用同一段上下文。
    AgentSessionLoad {
        /// 会话 ID。
        session_id: SessionId,
    },

    /// 删除一个会话的持久化文件。正在跑的会话会先取消，再删。
    AgentSessionDelete {
        /// 会话 ID。
        session_id: SessionId,
    },

    /// 回应一次审批请求。
    AgentApprove {
        /// 审批请求 ID（来自 `approval.request` 事件）。
        approval_id: ApprovalId,
        /// 批准或拒绝。
        decision: ApprovalDecision,
        /// 是否登记"以后都按这个完整动作放行"（规则键含规范化参数与沙箱档）。
        always: bool,
    },

    /// 读文件。
    FileRead {
        /// 相对项目根（或绝对）的路径。
        path: String,
    },

    /// 写文件（原子写；`baseHash` 用于检测冲突）。
    FileWrite {
        /// 文件路径。
        path: String,
        /// 新内容（UTF-8 文本）。
        content: String,
        /// 打开时读到的内容哈希（来自 `FileRead` 的 `data.hash`）；不匹配时拒绝覆盖。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 列目录（一层）。
    FileList {
        /// 目录路径。
        path: String,
    },

    /// 新建文件。
    FileCreate {
        /// 文件路径。
        path: String,
        /// 初始内容。
        content: String,
    },

    /// 重命名 / 移动文件。
    FileRename {
        /// 原路径。
        from: String,
        /// 新路径。
        to: String,
    },

    /// 删除文件。
    FileDelete {
        /// 文件路径。
        path: String,
        /// 是否移到回收站（否则永久删除）。
        to_trash: bool,
    },

    /// 应用一次 Agent 编辑中的若干块。
    EditApply {
        /// 编辑 ID（来自 `agent.diff` 事件）。
        edit_id: EditId,
        /// 接受的块序号（对应 `DiffHunk.index`）；空表示全部拒绝。
        accept_hunks: Vec<u32>,
    },

    /// 拒绝整次 Agent 编辑。
    EditReject {
        /// 编辑 ID。
        edit_id: EditId,
    },

    /// 开始全局搜索（结果通过 `file.search` 事件流式返回）。
    SearchStart {
        /// 查询串。
        query: String,
        /// 是否按正则解释。
        regex: bool,
        /// glob 过滤（空表示不过滤）。
        globs: Vec<String>,
    },

    /// 取消一次正在进行的搜索。
    SearchCancel {
        /// 搜索 ID（来自 `file.search` 事件）。
        search_id: SearchId,
    },

    /// 取诊断（编译错误 / 语言服务）。
    Diagnostics {
        /// 只要该文件的诊断；`None` 表示整个项目。
        #[serde(default)]
        path: Option<String>,
    },

    /// 启动 bot（起 supervisor、建连接、恢复 outbound）。
    BotStart {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 停止 bot（停止读取、取消、flush）。
    BotStop {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 向指定会话注入一条模拟入站消息（自测用，走与真实消息相同的链路）。
    BotInject {
        /// Bot ID。
        bot_id: BotId,
        /// 目标会话。
        conversation_id: ConversationId,
        /// 模拟的消息文本。
        text: String,
    },

    /// 列出当前项目的 bot 及其状态（UI 启动时播种运行态的唯一来源）。
    ///
    /// `data` 是 [`BotSummary`](super::BotSummary) 的数组；库里没有 bot 行时返回空数组，
    /// 不补建、不编造。
    BotList,

    /// 读一个 bot 的运行态读模型（`bot_runtime`）。
    ///
    /// `data` 是 [`BotRuntimeView`](super::BotRuntimeView)。未运行时仍返回对象（状态、名字、
    /// 平台必填，指标字段为 `null`），这样 UI 不必区分"没有这个 bot"和"这个 bot 停了"；
    /// 只有 bot 既不在库里、也不在 `bots.json` 声明里时才返回 `-32001`。
    BotRuntime {
        /// Bot ID.
        bot_id: BotId,
    },

    /// 读一个 bot 的项目级资料（`bot_profile`）。
    ///
    /// `data` 是 [`BotProfileView`](super::BotProfileView)：身份来自 `bot_list`，
    /// 人设与能力来自当前项目的 `hbot.json`；清单读不了时返回 `manifestError`，
    /// 不伪造空人设。
    BotProfile {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 读当前 Bot 的角色扮演只读视图（`bot_roleplay`）。
    ///
    /// `data` 是 [`BotRoleplayView`](super::BotRoleplayView)：角色卡、世界书、生效设置、
    /// 变量、最近记忆与空扫描的 system 预览。没有可用角色卡时 `active: false`，
    /// 不返回默认角色或示例内容。
    BotRoleplay {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 保存当前 Bot 的一个角色扮演编辑区（`bot_roleplay_save`）。
    ///
    /// `patch` 形状随 `section` 变化：角色卡是字段补丁，配置是配置字段补丁，
    /// 变量是 `{chat, global}` 全量替换，记忆是 `{action: add|update|delete}`。
    /// `baseHash` 是 `bot_roleplay` 返回的对应文件哈希；带上时外部改动会返回
    /// `-32003`，不会覆盖磁盘上的新内容。
    BotRoleplaySave {
        /// Bot ID。
        bot_id: BotId,
        /// 编辑区。
        section: super::BotRoleplaySection,
        /// 编辑补丁。
        #[ts(type = "unknown")]
        patch: serde_json::Value,
        /// 期望的目标文件内容哈希；`None` 表示不做冲突检查（仅供内部迁移）。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 列出当前 Bot 的角色扮演备份（`bot_roleplay_backups`）。
    BotRoleplayBackups {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 从备份恢复当前 Bot（`bot_roleplay_restore`）。Bot 必须已停止。
    BotRoleplayRestore {
        /// Bot ID。
        bot_id: BotId,
        /// `bot_roleplay_backups` 返回的目录名。
        backup_id: String,
    },

    /// 保存当前 Bot 项目清单的 `capabilities` 与 `permissions`（`bot_manifest_set`）。
    ///
    /// 两个字段都按核心 `Manifest` 的类型重新反序列化并跑完整校验；校验不过时
    /// 不写盘。未知字段、越权主机、坏定时器都会在这里被拒绝。
    BotManifestSet {
        /// Bot ID；用于定位当前项目并判断运行态。
        bot_id: BotId,
        /// 新的 `capabilities` 对象；`serde_json::Value` 由核心按强类型再解析。
        #[ts(type = "Record<string, unknown>")]
        capabilities: serde_json::Value,
        /// 新的 `permissions` 对象。
        #[ts(type = "Record<string, unknown>")]
        permissions: serde_json::Value,
        /// 期望的 `hbot.json` 内容哈希；文件不存在时为 `None`。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 为一本还没有角色卡的 Bot 创建第一张卡（`bot_roleplay_card_create`）。
    ///
    /// 只允许在没有 `character`、也没有读得到的角色卡时调用；卡片写在项目根
    /// `cards/<名字>.json`，并把这一个字段合并进角色扮演配置。已有卡不会被覆盖。
    BotRoleplayCardCreate {
        /// Bot ID。
        bot_id: BotId,
        /// 用户填写的卡片字段。
        draft: super::BotRoleplayCardDraft,
        /// 期望的配置文件内容哈希；配置文件尚不存在时为 `None`。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 从项目内文件导入角色卡或世界书（`bot_roleplay_import`）。
    ///
    /// 角色卡支持 JSON 与 PNG：原样复制到 `cards/`，再合并配置里的 `character`；
    /// 世界书支持 JSON：原样复制到 `worldbooks/`，再合并 `world`。目标文件自动取
    /// 唯一文件名，不覆盖已有素材；配置文件写入失败会清掉刚复制的素材。
    BotRoleplayImport {
        /// Bot ID。
        bot_id: BotId,
        /// 导入对象。
        kind: super::BotRoleplayTransferKind,
        /// 项目内相对路径。
        path: String,
        /// 期望的配置文件内容哈希；配置文件尚不存在时为 `None`。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 把当前角色卡或世界书导出到项目内文件（`bot_roleplay_export`）。
    ///
    /// 角色卡原样复制（JSON/PNG）；世界书导出当前外挂文件，或 JSON 卡内嵌
    /// `character_book`。目标已存在时默认拒绝，只有 `overwrite: true` 才替换。
    BotRoleplayExport {
        /// Bot ID。
        bot_id: BotId,
        /// 导出对象。
        kind: super::BotRoleplayTransferKind,
        /// 项目内相对路径。
        path: String,
        /// 是否允许覆盖已存在的目标文件。
        #[serde(default)]
        overwrite: bool,
    },

    /// 在项目根 `bots.json` 新建一个 Bot（`bot_create`）。
    ///
    /// `profile` 是每 Bot 配置档；`connection` 是平台连接参数。密钥只进输入，
    /// 不会出现在返回的 `BotProfileView`。`baseHash` 用于拒绝覆盖外部改动。
    BotCreate {
        /// 展示名；不能为空。
        name: String,
        /// 平台标识；不写等价于 `onebot11`。
        #[serde(default)]
        platform: Option<String>,
        /// 每 Bot 配置档；缺省为空配置。
        #[serde(default)]
        profile: Option<super::BotProfileConfig>,
        /// 平台连接参数。
        #[serde(default)]
        connection: Option<super::BotConnectionInput>,
        /// 期望的 `bots.json` 内容哈希；`None` 表示不检查。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 更新一个 Bot 的名称 / 平台 / 配置档 / 连接参数（`bot_update`）。
    ///
    /// 字段为 `None` 表示不改；要清空配置档就传空对象，不是传 `null`。
    BotUpdate {
        /// Bot ID。
        bot_id: BotId,
        /// 新展示名。
        #[serde(default)]
        name: Option<String>,
        /// 新平台标识。
        #[serde(default)]
        platform: Option<String>,
        /// 新配置档。
        #[serde(default)]
        profile: Option<super::BotProfileConfig>,
        /// 新连接参数（只写；不会回读密钥）。
        #[serde(default)]
        connection: Option<super::BotConnectionInput>,
        /// 期望的 `bots.json` 内容哈希；`None` 表示不检查。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 删除一个 Bot 的 `bots.json` 条目和库里的登记（`bot_delete`）。
    ///
    /// 正在运行的 Bot 返回 -32003；先 `bot_stop` 再删。
    BotDelete {
        /// Bot ID。
        bot_id: BotId,
        /// 期望的 `bots.json` 内容哈希；`None` 表示不检查。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 设置某个 Bot 是否随项目打开自动启动（`bots.json` 顶层 `autostart`）。
    ///
    /// 只改清单，不立即启动/停止；下次 `project_open` 生效。返回最新 `bot_profile`。
    BotAutostartSet {
        /// Bot ID。
        bot_id: BotId,
        /// 是否自动启动。
        autostart: bool,
        /// 期望的 `bots.json` 内容哈希；`None` 表示不检查。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 写一个 Bot 的完整配置档（`bot_profile_set`）。
    ///
    /// 与 `bot_persona_set` 的区别：后者只改人设，这条改 systemPrompt / 模型 / 知识 / 工具 / 权限。写入 `bots.json` 的 `profile`，不写项目级 `hbot.json`。
    BotProfileSet {
        /// Bot ID。
        bot_id: BotId,
        /// 新配置档。
        profile: super::BotProfileConfig,
        /// 期望的 `bots.json` 内容哈希；`None` 表示使用已记住的哈希。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 写这个 Bot 的 API key（`bot_secret_set`）。
    ///
    /// 只进不出：`data` 是 [`BotSecretStatusView`](super::BotSecretStatusView)，只返回
    /// `present` / `storage`。空串表示清除；Windows 落 DPAPI，其它平台落下数据目录内的
    /// 明文文件并由 `storage: "file"` 如实标记。
    BotSecretSet {
        /// Bot ID。
        bot_id: BotId,
        /// 新 key；空串清除。正文不写日志、不进错误。
        api_key: String,
    },

    /// 读这个 Bot 的 key 状态（`bot_secret_status`）。
    ///
    /// `data` 是 [`BotSecretStatusView`](super::BotSecretStatusView)；不回显正文。
    BotSecretStatus {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 用这个 Bot 当前的模型路由发一次最小探针（`bot_model_test`）。
    ///
    /// 如果 Bot 端点与自己的 key 都存在就走 Bot 级路由，否则回落宿主 `agent.json`。
    /// 只发固定短 prompt，不带工具、不写文件；失败原样报错。
    BotModelTest {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 把人设写回当前项目的 `hbot.json`（`bot_persona_set`）。
    ///
    /// 写入前校验字段长度与空项；`baseHash` 用于拒绝覆盖外部改动，缺省时使用
    /// 最近一次 `bot_profile` / `file_read` 记住的哈希。成功后返回新的
    /// [`BotProfileView`](super::BotProfileView)。
    /// 旧项目没有 `bots.json` 条目时仍写项目级 `persona`；有 per-Bot 条目时写该
    /// Bot 的 `profile.persona`（这是配置化迁移路径）。
    BotPersonaSet {
        /// Bot ID。
        bot_id: BotId,
        /// 新人设。
        persona: super::BotPersona,
        /// 期望的 `hbot.json` 内容哈希；`None` 表示使用已记住的哈希。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 在 Bot 详情「对话」页签试聊一次（`bot_chat`）。
    ///
    /// 按该 Bot 的 profile 人设 / systemPrompt / 模型覆盖调用宿主 provider；
    /// 角色扮演配置启用时可调用固定白名单里的记忆/变量工具，不写项目业务文件、
    /// 不落会话库。历史由 UI 随请求带来（最多 50 条、合计 32k 字符）。
    /// `data` 是 [`BotChatReply`](super::BotChatReply)。
    BotChat {
        /// Bot ID。
        bot_id: BotId,
        /// 对话历史（最后一条通常是本次 user 输入）。
        messages: Vec<super::BotChatMessage>,
    },

    /// 列出当前 Bot 的正式会话（`bot_session_list`）。
    ///
    /// `data` 是 `Vec<`[`BotSessionSummary`](super::BotSessionSummary)`>`，按
    /// `updatedAt` 降序；坏文件跳过，不让一份手改 JSON 卡死整页。
    BotSessionList {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 新建一份正式会话（`bot_session_create`）。
    ///
    /// 不传 `greeting` 时使用角色卡 `first_mes`；传空串表示明确要空白会话；
    /// 传非空文本时必须是当前角色卡的 `first_mes` 或某一条 `alternate_greetings`，
    /// 避免把任意文本伪装成角色卡开场白。`data` 是
    /// [`BotSessionView`](super::BotSessionView)。
    BotSessionCreate {
        /// Bot ID。
        bot_id: BotId,
        /// 自定义标题；缺省为“新会话”。
        #[serde(default)]
        title: Option<String>,
        /// 选中的开场白原文；`None` 走 `first_mes`，空串建空白会话。
        #[serde(default)]
        greeting: Option<String>,
    },

    /// 读一份正式会话（`bot_session_get`）。
    ///
    /// `data` 是 [`BotSessionView`](super::BotSessionView)。
    BotSessionGet {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID。
        session_id: hbot_core::BotSessionId,
    },

    /// 在正式会话里发一条消息（`bot_session_chat`）。
    ///
    /// 后端追加 user、调用现有 `bot_chat`、成功后才落 assistant；模型失败不写半轮。
    /// `data` 是 [`BotSessionReply`](super::BotSessionReply)。
    BotSessionChat {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID。
        session_id: hbot_core::BotSessionId,
        /// 用户输入；去空白后不能为空。
        text: String,
    },

    /// 重新生成最后一条助手回复（`bot_session_regenerate`）。
    ///
    /// 最后一条必须是 assistant；失败保持原会话不变。`data` 是
    /// [`BotSessionReply`](super::BotSessionReply)。
    BotSessionRegenerate {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID。
        session_id: hbot_core::BotSessionId,
    },

    /// 重命名一份正式会话（`bot_session_rename`）。
    ///
    /// `data` 是 [`BotSessionSummary`](super::BotSessionSummary)。
    BotSessionRename {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID。
        session_id: hbot_core::BotSessionId,
        /// 新标题；去首尾空白后 1..=60 字符。
        title: String,
    },

    /// 删除一份正式会话（`bot_session_delete`）。
    ///
    /// 文件不存在时 `deleted: false`，不报错；不要求 Bot 停止。
    /// `data` 是 [`BotSessionDeleteResult`](super::BotSessionDeleteResult)。
    BotSessionDelete {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID。
        session_id: hbot_core::BotSessionId,
    },

    /// 读项目进程模式（`bot_process_model`）。
    ///
    /// `data` 是 [`BotProcessView`](super::BotProcessView)。执行模型仍是“一项目一
    /// runtime 进程”；`runtimeScope: "bot"` 表示 `processMode: "bot"` 且项目只有一个 Bot，
    /// 该进程就是这个 Bot 的独占进程。
    BotProcessModel,

    /// 写项目进程模式（`bot_process_mode_set`）。
    ///
    /// 只写 `bots.json` 根上的 `processMode`，保留未知字段。`bot` 模式要求项目恰好一个
    /// Bot；不满足 `-32002`，`baseHash` 冲突 `-32003`。`data` 是
    /// [`BotProcessView`](super::BotProcessView)。
    BotProcessModeSet {
        /// `project`（默认，一个项目进程可含多个 Bot）/ `bot`（唯一 Bot 独占进程）。
        mode: String,
        /// 期望的 `bots.json` 内容哈希；`None` 表示使用已记住的哈希。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 读宿主进程指标（`host_process`）。
    ///
    /// `data` 是 [`HostProcessView`](super::HostProcessView)。Bot 与桌面壳同进程，
    /// 所以这是宿主进程的 PID / CPU / 内存；端口与网络延迟不在这个视图里伪造。
    HostProcess,

    /// 读平台适配器健康度（`adapter_list`）。
    ///
    /// `data` 是 [`AdapterView`](super::AdapterView) 的数组：当前项目每个 bot 一条，
    /// 连接状态来自适配器自报；没有打开项目 `-32002`。不联网、不读凭据。
    AdapterList,

    /// 读巡检快照（`inspection_snapshot`）。
    ///
    /// `data` 是 [`InspectionSnapshot`](super::InspectionSnapshot)：从当前项目的
    /// `bot_list` / `bot_runtime` / 最近 200 条 `run.log` 聚合。没有项目 `-32002`；
    /// 读日志失败 `-32006`。这是只读命令，不派发恢复、不写告警。
    InspectionSnapshot,

    /// 读工坊项目聚合视图（`studio_project`）。
    ///
    /// `data` 是 [`StudioProjectView`](super::StudioProjectView)：项目根 / 文件数、
    /// 清单摘要、Bot 摘要与运行态。没有打开项目时 `-32002`。
    StudioProject,

    /// 写工坊当前工作面（`studio_surface_set`）。
    ///
    /// 只写 `.hbot/studio.json` 的 `surface`，保留未知字段；合法值见
    /// `app::studio_state::SURFACES`。`baseHash` 不匹配时 `-32003`，未知值 `-32002`。
    StudioSurfaceSet {
        /// 工作面 id：`blueprint` / `workbench` / `capability` / `orchestration` /
        /// `evaluation` / `release` / `observe` / `engineering`。
        surface: String,
        /// 期望的 `.hbot/studio.json` 内容哈希；`None` 表示不检查。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 写工坊项目元数据（`studio_project_set`）。
    ///
    /// patch 语义：`None` 的字段不改；给出的字段整份替换（数组不是增量追加）。
    /// 所有字段写进 `.hbot/studio.json`，未知字段保留。`baseHash` 冲突 `-32003`。
    StudioProjectSet {
        /// 项目简述；`None` 不改，空串清空。
        #[serde(default)]
        brief: Option<String>,
        /// 验收标准；`None` 不改，空串清空。
        #[serde(default)]
        success: Option<String>,
        /// 项目版本说明；`None` 不改，空串清空。
        #[serde(default)]
        version: Option<String>,
        /// 渠道说明（整份替换，最多 12 项）。
        #[serde(default)]
        channels: Option<Vec<String>>,
        /// 项目预算说明（整份替换，最多 24 行）。
        #[serde(default)]
        limits: Option<Vec<super::StudioLimitItem>>,
        /// 项目策略说明；`None` 不改。
        #[serde(default)]
        policy: Option<String>,
        /// 计划步骤（整份替换）。
        #[serde(default)]
        plan: Option<Vec<super::StudioPlanItem>>,
        /// 制品登记（整份替换）。
        #[serde(default)]
        artifacts: Option<Vec<super::StudioArtifactItem>>,
        /// 检查项（整份替换；手工维护，不自动执行）。
        #[serde(default)]
        checks: Option<Vec<super::StudioCheckItem>>,
        /// 期望的 `.hbot/studio.json` 内容哈希；`None` 表示不检查。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 读平台能力目录（`platform_catalog`）。
    ///
    /// `data` 是 [`PlatformCatalogEntry`](super::PlatformCatalogEntry) 数组。项目无关，
    /// 不联网；`native` 是本项目真有适配器的平台，`catalog` 只是目录条目。
    PlatformCatalog,

    /// 在当前 Bot 的知识源里检索（`knowledge_search`）。
    ///
    /// 只读 `bots.json` profile 里 `knowledge` 登记的项目内文件；路径越界/文件不存在
    /// 记进 `sources[].error` 并跳过。空查询 `-32002`，未知 Bot `-32001`。
    KnowledgeSearch {
        /// 要检索的 Bot。
        bot_id: BotId,
        /// 查询原文（不能为空）。
        query: String,
        /// 最多返回多少条命中（1..=20）。
        limit: u32,
    },

    /// 读默认评测用例文件 `.hbot/eval/cases.json`（`evaluation_cases_read`）。
    ///
    /// 文件不存在时返回空列表（编辑器可从零新建），不创建空文件。
    /// `data` 是 [`EvaluationCasesView`](super::EvaluationCasesView)。
    EvaluationCasesRead,

    /// 整体保存默认评测用例文件（`evaluation_cases_save`）。
    ///
    /// 采用乐观并发：`base_hash` 与磁盘当前内容不一致时返回冲突。`data` 是
    /// [`EvaluationCasesView`](super::EvaluationCasesView)。
    EvaluationCasesSave {
        /// 要写入的完整用例列表；至少一条，查询不能为空。
        cases: Vec<EvaluationCaseView>,
        /// 读取时拿到的哈希；首次创建传 `null`。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 跑一组知识评测用例（`evaluation_run`）。
    ///
    /// 用例文件是 `.hbot/eval/cases.json`（或命令给的 `path`），形状：
    /// `[{ "name": "...", "query": "...", "expect": ["片段"] }]`。每条用例都真查知识源，
    /// 命中段落包含任一 `expect` 片段才算通过；没有 `expect` 的用例记为失败而不是跳过。
    EvaluationRun {
        /// 要评测的 Bot。
        bot_id: BotId,
        /// 用例文件（项目内相对路径）；`None` 用 `.hbot/eval/cases.json`。
        #[serde(default)]
        path: Option<String>,
    },

    /// 读 Agent 运行账本（`agent_run_ledger`）。
    ///
    /// 从 `logs` 表的 `source = 'agent'` 行聚合，按 `[session 短前缀]` 分会话；不是新的
    /// 运行记录表，也不含完整会话 ID。`limit` 是会话条数（1..=100）。
    AgentRunLedger {
        /// 最多返回多少个会话。
        limit: u32,
    },

    /// 读取本轮 Agent 会装配的工具表（`agent_tool_list`）。
    ///
    /// `data` 是 [`AgentToolList`](super::AgentToolList)：内置工具按注册顺序在前，随后是
    /// 已启用且清单合法的运行时插件工具。只读；没有项目 `-32002`。它不执行任何工具，
    /// 也不代表运行时已授权（沙箱、审批、设备能力仍在调用时判）。
    AgentToolList,

    /// 列出已安装的运行时插件（`plugin_list`）。
    ///
    /// `data` 是 [`PluginView`](super::PluginView) 数组。项目无关的目录读取；坏清单也列出，
    /// 但 `valid=false` 且不会进 Agent 工具表。没有项目 `-32002`。
    PluginList,

    /// 列出 `.hbot/plugin-catalog` 里可安装的插件（`plugin_catalog`）。
    ///
    /// `data` 是 [`PluginCatalogEntryView`](super::PluginCatalogEntryView) 数组。
    PluginCatalog,

    /// 从项目内 `.hbot/plugin-catalog/<id>` 安装插件（`plugin_install`）。
    ///
    /// 只拷贝常规文件、不跟随符号链接；目标已存在 `-32003`，目录/清单不合法 `-32002`。
    /// `data` 是安装后的 [`PluginView`](super::PluginView)。
    PluginInstall {
        /// 插件 id（目录名，必须与清单 `id` 一致）。
        plugin_id: String,
    },

    /// 卸载一个已安装插件（`plugin_uninstall`）：只删 `.hbot/plugins/<id>`。
    PluginUninstall {
        /// 插件 id。
        plugin_id: String,
    },

    /// 启停一个已安装插件（`plugin_set_enabled`）：只改清单 `enabled`，保留未知字段。
    PluginSetEnabled {
        /// 插件 id。
        plugin_id: String,
        /// 目标状态。
        enabled: bool,
    },

    /// 试跑一个已安装插件的工具（`plugin_invoke_tool`）。
    ///
    /// 这是**用户本地的显式动作**，不走 Agent 审批；命令插件因此按 `danger` 沙箱执行，
    /// 且程序仍必须在 `hbot.json` 的命令白名单里。`data` 是
    /// [`PluginInvokeResult`](super::PluginInvokeResult)。插件不存在 `-32001`，
    /// 清单/参数非法或未启用 `-32002`，权限不足 `-32003`。
    PluginInvokeTool {
        /// 插件 id。
        plugin_id: String,
        /// 工具 id。
        tool_id: String,
        /// JSON 参数对象；缺省 `{}`。
        #[serde(default)]
        #[ts(type = "Record<string, unknown>")]
        args: Option<serde_json::Value>,
    },

    /// 发布一个本地版本（`release_publish`）。
    ///
    /// 校验清单、入口和 Bot 登记后，把源文件（不含 `bots.json` 等配置与密钥）复制到
    /// `<data_dir>/releases/<project>/vN/`，返回 [`ReleaseView`](super::ReleaseView)。
    /// 运行中的 Bot 不能发布：先停机，避免快照到半个文件。
    ReleasePublish,

    /// 列出本地发布版本（`release_list`），按版本号从新到旧。
    ReleaseList,

    /// 回滚到某个本地版本（`release_rollback`）。
    ///
    /// 先重算并核对 `artifactHash`，再把制品里的文件写回项目；不会删除制品之外的文件。
    /// 运行中的 Bot 不能回滚；没有项目 `-32002`，版本不存在 `-32001`。
    ReleaseRollback {
        /// 版本号（`v1`、`v2`……）。
        version: String,
    },

    /// 把一个本地版本推到用户配置的 HTTPS 目标（`release_deploy`）。
    ///
    /// 从 `<data_dir>/releases/<project>/<version>/files` 读取并**先重算 `artifactHash`**，
    /// 不一致就拒绝上传。body 形状 `hbot.deploy/v1`（见 `app/deploy.rs`）；token 只从
    /// 环境变量 `HBOT_DEPLOY_TOKEN` 读，不落项目文件、不回显。仅 HTTPS；只有回环地址
    /// 允许 HTTP；不跟随重定向。`data` 是 [`DeployResult`](super::DeployResult)。
    ReleaseDeploy {
        /// 要部署的本地版本号。
        version: String,
        /// 目标 URL（HTTPS；`http://127.0.0.1` 这类回环地址也允许）。
        target: String,
    },

    /// 处置一个 Bot 的巡检告警（`inspection_alert_set`）。
    ///
    /// `data` 为空；写成功返回 ok，写失败 `-32006`。`ack` 记录确认时间，`silence`
    /// 记录静默截止时间（`silenceMinutes` 必填，1–1440），`clear` 同时清掉两者。
    InspectionAlertSet {
        /// Bot ID。
        bot_id: BotId,
        /// 处置动作。
        action: super::InspectionAlertAction,
        /// 静默分钟数；只有 `silence` 需要。
        #[serde(default)]
        silence_minutes: Option<u32>,
    },

    /// 读巡检设置（`inspection_settings_get`）。
    ///
    /// `data` 是 [`InspectionSettingsView`](super::InspectionSettingsView)。文件不存在时返回
    /// 默认值，不替用户创建文件；没有项目 `-32002`。
    InspectionSettingsGet,

    /// 改巡检设置（`inspection_settings_set`）。
    ///
    /// `patch` 里 `null` 字段不修改；`baseHash` 与当前文件不一致时 `-32003`，不覆盖别人
    /// 刚写的内容。`data` 是写入后的完整视图（含新 hash）。
    InspectionSettingsSet {
        /// 本次要改的字段。
        patch: super::InspectionSettingsPatch,
        /// 读到的旧 hash；`null` 表示跳过冲突检测（仅首次写入用）。
        #[serde(default)]
        base_hash: Option<String>,
    },

    /// 列出某个 bot 已登记的会话。
    ///
    /// `data` 是 [`ConversationSummary`](super::ConversationSummary) 的数组；没有会话时返回
    /// 空数组，**不补建、不编造**。存在的理由是 `bot_inject` 需要 `conversationId`，而 UI
    /// 此前唯一的获取途径是正则匹配日志里的一行——那是脏办法。
    ///
    /// `local` 平台启动后会有一条 `externalId = local:default` 的 `private` 会话，它就是
    /// 本地试跑要交给 `bot_inject` 的那个 id。
    BotConversations {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 列当前项目的全部功能包（只读，不依赖会话）。
    ///
    /// `data` 是 [`ProjectFeatureView`](super::ProjectFeatureView) 的数组，顺序按功能包 id。
    /// 这是项目共享目录：`defaultEnabled` 只是新会话默认值，不代表某个会话的实际开关；
    /// 某个会话的状态仍看 `bot_features`。项目没有 `src/features/` 时返回空数组，不报错。
    ProjectFeatures,

    /// 列一个会话的功能包开关与配置。
    ///
    /// `data` 是 [`FeatureView`](super::FeatureView) 的数组，顺序按功能包 id。
    /// 功能包清单来自项目（`src/features/*/feature.json`）；没有清单时返回空数组，
    /// 不报错。某功能包在本会话没有覆盖行时用清单默认值。
    BotFeatures {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID（`bot_conversations` 返回的那个）。
        conversation_id: ConversationId,
    },

    /// 改一个会话的功能包开关与配置（upsert）。
    ///
    /// `enabled` 必填；`config` 为 `null` 表示保留原配置，只切开关。`data` 是写入后的
    /// [`FeatureView`](super::FeatureView)。功能包 id 必须存在于项目清单，否则 `-32004`。
    BotFeatureSet {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID。
        conversation_id: ConversationId,
        /// 功能包 id。
        feature_id: String,
        /// 新的开关。
        enabled: bool,
        /// 新配置；`null` = 保留原配置。
        #[serde(default)]
        #[ts(type = "Record<string, unknown> | null")]
        config: Option<serde_json::Value>,
    },

    /// 删除一个会话的功能包覆盖，恢复到清单默认值。
    ///
    /// `data` 是删除后的完整 [`FeatureView`](super::FeatureView) 列表。覆盖不存在时
    /// 幂等成功；功能包 id 必须仍存在于项目清单，否则 `-32004`。
    BotFeatureReset {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID。
        conversation_id: ConversationId,
        /// 功能包 id。
        feature_id: String,
    },

    /// 列当前 Bot 的功能包默认开关与配置（跨会话共享）。
    ///
    /// `data` 是 [`FeatureDefaultView`](super::FeatureDefaultView) 的数组，顺序按功能包 id。
    /// 这是「会话覆盖 > Bot 默认 > 清单默认」里的中间层：没有 Bot 默认行时用清单
    /// `defaultEnabled`，`updatedAt` 为 `null`。项目没有功能包时返回空数组。
    BotFeatureDefaults {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 改当前 Bot 的功能包默认开关与配置（upsert）。
    ///
    /// `config = null` 表示保留原配置；`Some` 必须是 JSON 对象。`data` 是写入后的
    /// [`FeatureDefaultView`](super::FeatureDefaultView) 列表。功能包 id 必须存在于项目清单，
    /// 否则 `-32004`。
    BotFeatureDefaultSet {
        /// Bot ID。
        bot_id: BotId,
        /// 功能包 id。
        feature_id: String,
        /// 新的默认开关。
        enabled: bool,
        /// 新配置；`null` = 保留原配置。
        #[serde(default)]
        #[ts(type = "Record<string, unknown> | null")]
        config: Option<serde_json::Value>,
    },

    /// 删除当前 Bot 的一条功能包默认，恢复清单 `defaultEnabled`（幂等）。
    ///
    /// `data` 是删除后的完整 [`FeatureDefaultView`](super::FeatureDefaultView) 列表。
    BotFeatureDefaultReset {
        /// Bot ID。
        bot_id: BotId,
        /// 功能包 id。
        feature_id: String,
    },

    /// 读一个会话的真实收发历史（`inbound` + `outbound` 合并，时间升序）。
    ///
    /// `data` 是 [`BotHistoryMessage`](super::BotHistoryMessage) 的数组；没有历史时返回
    /// 空数组。它只读账本，不注入、不重发、不改状态，给启动页的运行时联调面板显示
    /// **平台实际收到的消息和实际发出的回复**，而不是只从 `[reply]` 日志里猜。
    BotHistory {
        /// Bot ID。
        bot_id: BotId,
        /// 会话 ID（`bot_conversations` 返回的那个）。
        conversation_id: ConversationId,
        /// 最多返回多少条；超上限按上限算，不报错。
        limit: usize,
    },

    /// 列最近的后台作业（`bot_jobs` 表），**新的在前**。
    ///
    /// `data` 是 [`JobView`](super::JobView) 的数组。终态行也回：面板要能看到
    /// 「刚才那条失败了」这类结果，只列 pending/running 等于让失败悄无声息。
    ///
    /// 这是**只读快照**，不派发、不改状态；`limit` 有上限（超了按上限算，不报错），
    /// 因为面板只需要最近若干条。
    BotJobs {
        /// Bot ID。
        bot_id: BotId,
        /// 最多返回多少条。
        limit: usize,
    },

    /// 人工重试一条 **failed / cancelled** 的后台作业。
    ///
    /// 只把这一条改回 `pending` 并把 `attempts` 归零；`done` 不允许重放。
    /// `data` 是更新后的 [`JobView`](super::JobView)。
    BotJobRetry {
        /// Bot ID。
        bot_id: BotId,
        /// 作业行主键。
        job_id: JobId,
    },

    /// 人工取消一条 **pending** 的后台作业。
    ///
    /// 运行中的作业没有可用取消令牌，不能在这里假装取消；要停的是 Bot 本身。
    /// `data` 是更新后的 [`JobView`](super::JobView)。
    BotJobCancel {
        /// Bot ID。
        bot_id: BotId,
        /// 作业行主键。
        job_id: JobId,
    },

    /// 列最近的会话等待（`bot_waits` 表），**新的在前**。
    ///
    /// `data` 是 [`WaitView`](super::WaitView) 的数组。与 `BotJobs` 同口径：
    /// 终态行（`fulfilled` / `expired` / `cancelled`）一起回，由 UI 决定怎么显示。
    BotWaits {
        /// Bot ID。
        bot_id: BotId,
        /// 最多返回多少条。
        limit: usize,
    },

    /// 列某个 bot 的人工工单（`bot_kv` 里 `ticket:` 前缀的只读快照），**新的在前**。
    ///
    /// `data` 是 [`TicketView`](super::TicketView) 的数组。工单由 chat / workflow 模板写入，
    /// 不是核心表；核心只按约定前缀读取，不校验业务状态、不改单。`limit` 超上限按
    /// 上限算，空数组是合法结果。
    BotTickets {
        /// Bot ID。
        bot_id: BotId,
        /// 最多返回多少条。
        limit: usize,
    },

    /// 改一条人工工单的状态（`open` / `closed` / `cancelled`）。
    ///
    /// 工单不是核心表；这里只改 `ticket:` KV 记录里的 `status` 字段，保留其余字段与
    /// 到期时间。`expectedStatus` 是调用方读到的旧状态（还接受 `claimed`），用来防止
    /// 两个操作员互相覆盖。写入后按模板约定联动：结束 / 撤销清 `handoff:` 让 Bot 恢复
    /// 自动回复，重新打开补回；同 id 的 `tickets:` 台账行和 workflow `request:` 单同步
    /// 状态。`data` 是更新后的 [`TicketView`](super::TicketView)。
    BotTicketSetStatus {
        /// Bot ID。
        bot_id: BotId,
        /// 工单 ID（模板生成，不是 KV key）。
        ticket_id: String,
        /// 新状态：`open` / `closed` / `cancelled`。
        status: String,
        /// 调用方读到的旧状态；与当前值不同就回冲突，不盲目覆盖。
        expected_status: String,
    },

    /// 清理一个 RPG 玩家指定的对局记录（`rpg:session:` KV 键）。
    ///
    /// 只删调用方明确列出的、属于该玩家的 session 键；玩家档案（等级、金币等）不动。
    /// 这是运营侧的“把玩家从卡住的对局里放出来”，不是删档。`data` 是
    /// [`BotPlayerClearResult`](super::BotPlayerClearResult)。
    BotPlayerClearSessions {
        /// Bot ID。
        bot_id: BotId,
        /// 玩家 sender id；每个 key 必须以 `rpg:session:` 开头并以 `:<senderId>` 结尾。
        sender_id: String,
        /// 要清理的完整 KV key；最多 128 条，重复键按一次算。
        keys: Vec<String>,
    },

    /// 读当前 Bot 的一段 KV 快照（按前缀，**只读**）。
    ///
    /// 给项目自己的读模型用：RPG 玩家档案、运营面板等。核心不认识值的业务语义，
    /// 只按前缀把 `key` / `valueJson` / `updatedAt` / `expiresAt` 原样交出去；
    /// 坏 JSON 不在核心层解析，UI 自己决定怎么显示。
    ///
    /// `prefix` 必须非空，避免一条命令把整个 Bot 的键值（可能含敏感状态）全拖出来；
    /// `limit` 夹到 [`MAX_BOT_KV_LIMIT`](crate::app::handlers::bots::MAX_BOT_KV_LIMIT)。
    BotKvList {
        /// Bot ID。
        bot_id: BotId,
        /// key 的字面前缀（例如 `rpg:profile:`）。
        prefix: String,
        /// 最多返回多少条。
        limit: usize,
    },

    /// 查某个 bot 的设备会话状态。
    ///
    /// `data` 是 [`DeviceStatus`](super::DeviceStatus)；从没有过会话时 `state` 为
    /// `none`、其余字段为 `null`（**不是** `data: null` —— UI 需要 `sub`/`allowedApps`
    /// 这两条空数组来画设置页）。
    DeviceStatus {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 开一个限时设备会话（**用户拍板**的那一层闸）。
    ///
    /// `sub` 是请求的子能力，最终生效的是**清单声明 ∩ 宿主设置 ∩ 本次请求**三者交集
    /// （交出来是空集就回 `-32002`，不"就近给一个"）。`minutes` 缺省按设置里的
    /// 默认值，硬上限 30 分钟。
    ///
    /// 用户可能从来没见过这条命令 —— 它由设置页/托盘/快捷键走，Agent 不能自己调
    /// （Agent 只能发 [`Command::DeviceRequest`]）。
    DeviceGrant {
        /// Bot ID。
        bot_id: BotId,
        /// 请求的子能力（`screen` / `ocr` / `input` / `window` / `clipboard`）。
        sub: Vec<String>,
        /// 允许的应用（映像名）；空数组 = 全拒。
        allowed_apps: Vec<String>,
        /// 会话时长（分钟）；`None` = 用设置的默认值。
        minutes: Option<u32>,
    },

    /// 立刻结束设备会话。**幂等**：没有活跃会话时也成功。
    ///
    /// 这是"一键全局撤销"的入口，四个触发点（设置页按钮、托盘菜单、快捷键、
    /// `device_revoke` 命令）都走它，不各写一份。
    DeviceRevoke {
        /// Bot ID。
        bot_id: BotId,
    },

    /// Agent 请求一次设备授权（**不是**授权本身）。
    ///
    /// `data` 是 `null`；结果经 `device.status`（若用户批准）或 `device.status`
    /// 的 `denied` 状态回来。存在的理由：Agent 不能用 [`Command::DeviceGrant`]
    /// 给自己开权限，否则"用户拍板"这一层就没有了。
    DeviceRequest {
        /// Bot ID。
        bot_id: BotId,
        /// 请求的子能力。
        sub: Vec<String>,
        /// 给用户看的理由（Agent 自己写，**不可信数据**，UI 只展示不执行）。
        reason: String,
    },

    /// 读宿主模型/沙箱设置（`<data_dir>/agent.json` 的安全投影）。
    ///
    /// `data` 是 [`HostSettingsView`](super::HostSettingsView)：`apiKey` 只给是否存在，
    /// 环境变量覆盖只给变量名。文件不存在不是错误，返回默认值 + 空字段。
    SettingsGet,

    /// 读本地最小指标集（H-01）：首条消息耗时、会话崩溃、Agent 修复尝试/成功、
    /// `ctx.ai` token。只读本地 `metrics` 表；不联网、不上传。窗口固定 30 天。
    MetricsSummary,

    /// 读启动台消息曲线（按小时分桶的真实 inbound / outbound 计数）。
    ///
    /// `hours` 允许 1..=168；只返回有消息的桶，不补 0 点。
    MetricsTimeline {
        /// 回看小时数。
        hours: u32,
    },

    /// 写宿主模型/沙箱设置里**允许写**的字段。
    ///
    /// `settings.apiKey` 是只写字段：可以写入新密钥，空串表示清除；命令返回的
    /// [`HostSettingsView`](super::HostSettingsView) 永远只给“是否已配置”，不回显值。
    /// 写入前逐字段校验；失败 `-32002`，不会“就近取合法值”。
    SettingsSet {
        /// 只改给出的字段；`null` / 缺省表示不动。
        settings: super::HostSettingsPatch,
    },

    /// 读宿主级设备设置（`<data_dir>/device.json`）。
    ///
    /// `data` 是 [`DeviceSettings`](super::DeviceSettings)。这是**宿主**设置，不是
    /// 某个 bot 的会话：会话由 [`Command::DeviceGrant`] 开，设置属于这台机器。
    DeviceSettingsGet,

    /// 写宿主级设备设置。
    ///
    /// 校验失败一律 `-32002`（不"就近取一个合法值"）：`capabilities` 里有不认识的
    /// 名字、`maxMinutes` 超过硬上限 30、`defaultMinutes` 大于 `maxMinutes`、应用名
    /// 是空串——都当场报错，因为静默修正会让用户以为自己设的就是生效的那份。
    ///
    /// 写入后立刻对**下一次**设备调用生效（闸不缓存设置），并且会发一条
    /// `device.settings` 事件让所有窗口对齐。已经开着的会话：时长与子能力不变
    /// （那是用户在不同时刻点头的两次决定），但 `allowedApps` 与总开关的收紧会在
    /// 下一次调用上就生效（`host_ceiling_allows` 每次重查）。
    DeviceSettingsSet {
        /// 新的整份设置（不是补丁：少写的字段按默认值算，调用方要传全量）。
        settings: super::DeviceSettings,
    },

    /// 回放历史入站消息，用**当前代码**重跑一遍并逐条对比。
    ///
    /// 这是只读操作：不写库、不联网、不动正在跑的那个 bot —— 它另起一个全新 isolate
    /// 逐条 dispatch，回复只收集在内存里。`data` 是
    /// [`ReplayReport`](super::ReplayReport)。
    ///
    /// 失败通道：没有可回放的历史 `-32001`、参数非法（`limit: 0`）`-32002`、
    /// 编译当前代码失败或 isolate 起不来 `-32006`（文案里带真实原因）。
    ReplayRun {
        /// Bot ID。
        bot_id: BotId,
        /// 时间下界（Unix 毫秒）；`null` 表示不限。
        from: Option<i64>,
        /// 最多回放多少条；`null` 表示全量（`0` 是 `-32002`，不"等于全量"）。
        limit: Option<u32>,
    },

    /// 把一批历史入站存成夹具文件（JSON 数组），供以后不依赖库重跑。
    ///
    /// 只读数据库、只写这一个文件；**不联网、不动正在跑的 bot**。
    /// `data` 是 [`SavedFixture`](super::SavedFixture)。
    ///
    /// 失败通道：没有可保存的历史 `-32001`、`limit: 0` 或路径为空 / 解析后落在项目外
    /// `-32002`、写盘失败 `-32006`。路径按项目根解析：相对路径落在项目内，
    /// **不允许**写到项目外（`-32002`）。
    ///
    /// 父目录**可以不存在**（连同父目录一起建，原子写：先写 `.<name>.tmp` 再 rename）：
    /// UI 的默认路径 `.hbot/fixtures/<bot>-<时间>.json` 第一次保存时目录必然还不存在，
    /// 若把它当参数错误，默认路径就永远存不下来。这条是 2026-11-17 与实现对齐后的口径
    /// （此前文档写"父目录不存在 → `-32002`"，是错的）。
    ReplaySaveFixture {
        /// Bot ID。
        bot_id: BotId,
        /// 时间下界（Unix 毫秒）；`null` 表示不限。
        from: Option<i64>,
        /// 最多导出多少条；`null` 表示全量。
        limit: Option<u32>,
        /// 目标文件（相对项目根，或项目内的绝对路径）。
        path: String,
    },

    /// 把一份夹具从头跑一遍（不查库、不需要历史）。
    ///
    /// 用途：把 `ReplaySaveFixture` 导出的、或从别处拿到的夹具当回归用例跑，
    /// 看当前代码会回什么。**不写库、不联网**。`data` 是
    /// [`FixtureRunReport`](super::FixtureRunReport)。
    ///
    /// 失败通道：路径为空/绝对路径在项目外/文件不存在或不是 JSON 数组 `-32002`、
    /// 编译当前代码失败或 isolate 起不来 `-32006`。
    FixtureRun {
        /// Bot ID。
        bot_id: BotId,
        /// 夹具文件（相对项目根，或项目内的绝对路径）。
        path: String,
    },

    /// 设置断点（调试构建）。
    ///
    /// 断点是**按 bot 的沙箱**生效的：同一份源码在不同 bot 的 isolate 里可以是不同版本。
    ///
    /// 整份替换语义：`breakpoints` 是这个文件的**全部**断点，不在列表里的行会被清掉。
    /// `breakpoints: []` 表示取消该文件的全部断点。
    DebugSetBreakpoints {
        /// Bot ID。
        bot_id: BotId,
        /// 源文件路径（项目内相对路径）。
        file: String,
        /// 这个文件的全部断点（行号 + 可选条件）。
        breakpoints: Vec<DebugBreakpoint>,
    },

    /// 继续执行（步进后的恢复）。
    DebugResume {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 单步执行。
    DebugStep {
        /// Bot ID。
        bot_id: BotId,
        /// 步进方向。
        kind: StepKind,
    },

    /// 取最近 N 条运行日志。
    LogsTail {
        /// Bot ID；`None` 表示全项目（含 Agent 行）。
        bot_id: Option<BotId>,
        /// 条数上限。
        limit: usize,
    },
}

impl Command {
    /// 线格式的 `"type"` 值（`app_info`、`file_write`…）。
    ///
    /// 供日志、错误信息与 `dispatch` 分支使用。必须与 serde 的 `tag` 一致：
    /// `crates/hbot-rpc/tests/commands.rs` 里有一条测试逐条比对序列化结果，
    /// 改名忘了同步这里就会红。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::AppInfo => "app_info",
            Self::ProjectOpen { .. } => "project_open",
            Self::ProjectCreate { .. } => "project_create",
            Self::ProjectConnectRemote { .. } => "project_connect_remote",
            Self::AgentSend { .. } => "agent_send",
            Self::AgentCancel { .. } => "agent_cancel",
            Self::AgentSessions => "agent_sessions",
            Self::AgentSessionsPage { .. } => "agent_sessions_page",
            Self::AgentSessionsPrune { .. } => "agent_sessions_prune",
            Self::AgentSessionLoad { .. } => "agent_session_load",
            Self::AgentSessionDelete { .. } => "agent_session_delete",
            Self::AgentApprove { .. } => "agent_approve",
            Self::FileRead { .. } => "file_read",
            Self::FileWrite { .. } => "file_write",
            Self::DirList { .. } => "dir_list",
            Self::FileList { .. } => "file_list",
            Self::FileCreate { .. } => "file_create",
            Self::FileRename { .. } => "file_rename",
            Self::FileDelete { .. } => "file_delete",
            Self::EditApply { .. } => "edit_apply",
            Self::EditReject { .. } => "edit_reject",
            Self::SearchStart { .. } => "search_start",
            Self::SearchCancel { .. } => "search_cancel",
            Self::Diagnostics { .. } => "diagnostics",
            Self::BotStart { .. } => "bot_start",
            Self::BotStop { .. } => "bot_stop",
            Self::BotInject { .. } => "bot_inject",
            Self::BotList => "bot_list",
            Self::BotRuntime { .. } => "bot_runtime",
            Self::BotProfile { .. } => "bot_profile",
            Self::BotRoleplay { .. } => "bot_roleplay",
            Self::BotRoleplaySave { .. } => "bot_roleplay_save",
            Self::BotRoleplayBackups { .. } => "bot_roleplay_backups",
            Self::BotRoleplayRestore { .. } => "bot_roleplay_restore",
            Self::BotRoleplayCardCreate { .. } => "bot_roleplay_card_create",
            Self::BotRoleplayImport { .. } => "bot_roleplay_import",
            Self::BotRoleplayExport { .. } => "bot_roleplay_export",
            Self::BotManifestSet { .. } => "bot_manifest_set",
            Self::BotCreate { .. } => "bot_create",
            Self::BotUpdate { .. } => "bot_update",
            Self::BotDelete { .. } => "bot_delete",
            Self::BotAutostartSet { .. } => "bot_autostart_set",
            Self::BotProfileSet { .. } => "bot_profile_set",
            Self::BotSecretSet { .. } => "bot_secret_set",
            Self::BotSecretStatus { .. } => "bot_secret_status",
            Self::BotModelTest { .. } => "bot_model_test",
            Self::BotPersonaSet { .. } => "bot_persona_set",
            Self::BotChat { .. } => "bot_chat",
            Self::BotSessionList { .. } => "bot_session_list",
            Self::BotSessionCreate { .. } => "bot_session_create",
            Self::BotSessionGet { .. } => "bot_session_get",
            Self::BotSessionChat { .. } => "bot_session_chat",
            Self::BotSessionRegenerate { .. } => "bot_session_regenerate",
            Self::BotSessionRename { .. } => "bot_session_rename",
            Self::BotSessionDelete { .. } => "bot_session_delete",
            Self::BotProcessModel => "bot_process_model",
            Self::BotProcessModeSet { .. } => "bot_process_mode_set",
            Self::HostProcess => "host_process",
            Self::InspectionSnapshot => "inspection_snapshot",
            Self::StudioProject => "studio_project",
            Self::StudioSurfaceSet { .. } => "studio_surface_set",
            Self::StudioProjectSet { .. } => "studio_project_set",
            Self::PlatformCatalog => "platform_catalog",
            Self::KnowledgeSearch { .. } => "knowledge_search",
            Self::EvaluationCasesRead => "evaluation_cases_read",
            Self::EvaluationCasesSave { .. } => "evaluation_cases_save",
            Self::EvaluationRun { .. } => "evaluation_run",
            Self::AgentRunLedger { .. } => "agent_run_ledger",
            Self::AgentToolList => "agent_tool_list",
            Self::PluginList => "plugin_list",
            Self::PluginCatalog => "plugin_catalog",
            Self::PluginInstall { .. } => "plugin_install",
            Self::PluginUninstall { .. } => "plugin_uninstall",
            Self::PluginSetEnabled { .. } => "plugin_set_enabled",
            Self::PluginInvokeTool { .. } => "plugin_invoke_tool",
            Self::ReleasePublish => "release_publish",
            Self::ReleaseList => "release_list",
            Self::ReleaseRollback { .. } => "release_rollback",
            Self::ReleaseDeploy { .. } => "release_deploy",
            Self::AdapterList => "adapter_list",
            Self::InspectionAlertSet { .. } => "inspection_alert_set",
            Self::InspectionSettingsGet => "inspection_settings_get",
            Self::InspectionSettingsSet { .. } => "inspection_settings_set",
            Self::BotConversations { .. } => "bot_conversations",
            Self::ProjectFeatures => "project_features",
            Self::BotFeatures { .. } => "bot_features",
            Self::BotFeatureSet { .. } => "bot_feature_set",
            Self::BotFeatureReset { .. } => "bot_feature_reset",
            Self::BotFeatureDefaults { .. } => "bot_feature_defaults",
            Self::BotFeatureDefaultSet { .. } => "bot_feature_default_set",
            Self::BotFeatureDefaultReset { .. } => "bot_feature_default_reset",
            Self::BotHistory { .. } => "bot_history",
            Self::BotJobs { .. } => "bot_jobs",
            Self::BotJobRetry { .. } => "bot_job_retry",
            Self::BotJobCancel { .. } => "bot_job_cancel",
            Self::BotWaits { .. } => "bot_waits",
            Self::BotTickets { .. } => "bot_tickets",
            Self::BotTicketSetStatus { .. } => "bot_ticket_set_status",
            Self::BotPlayerClearSessions { .. } => "bot_player_clear_sessions",
            Self::BotKvList { .. } => "bot_kv_list",
            Self::SettingsGet => "settings_get",
            Self::MetricsSummary => "metrics_summary",
            Self::MetricsTimeline { .. } => "metrics_timeline",
            Self::SettingsSet { .. } => "settings_set",
            Self::DeviceStatus { .. } => "device_status",
            Self::DeviceGrant { .. } => "device_grant",
            Self::DeviceRevoke { .. } => "device_revoke",
            Self::DeviceRequest { .. } => "device_request",
            Self::DeviceSettingsGet => "device_settings_get",
            Self::DeviceSettingsSet { .. } => "device_settings_set",
            Self::ReplayRun { .. } => "replay_run",
            Self::ReplaySaveFixture { .. } => "replay_save_fixture",
            Self::FixtureRun { .. } => "fixture_run",
            Self::DebugSetBreakpoints { .. } => "debug_set_breakpoints",
            Self::DebugResume { .. } => "debug_resume",
            Self::DebugStep { .. } => "debug_step",
            Self::LogsTail { .. } => "logs_tail",
        }
    }
}
