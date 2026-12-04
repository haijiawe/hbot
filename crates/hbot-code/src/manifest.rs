//! `hbot.json` — the project manifest, and the skeleton `hbot new` writes.
//!
//! The manifest is the **only** place a project declares what it is and how much
//! sandbox it gets. It is parsed once at start-up / on save, never per message
//! (`docs/02-architecture.md` §6.1), so it can afford to be strict: every struct
//! here is `deny_unknown_fields`, because a typo in `limits.handlerMs` silently
//! doing nothing is worse than a refused start.
//!
//! Limits are **clamped by refusal, not by silence**: a manifest asking for more
//! than the host allows fails to load with [`CodeError::ManifestInvalid`]. The
//! conversion to [`Limits`] additionally clamps, but only as a second line of
//! defence for hand-built [`ManifestLimits`] values — a value that came from
//! [`load`] has already been checked.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use hbot_core::DeviceCapability;

use crate::compile::ENTRY_MODULE;
use crate::dts;
use crate::error::CodeError;
use crate::limits::Limits;

/// Manifest file name in the project root.
pub const MANIFEST_FILE: &str = "hbot.json";

/// Default entry module (`docs/06-ide.md`: 入口由 `hbot.json` 的 `entry` 指定).
pub const DEFAULT_ENTRY: &str = ENTRY_MODULE;

/// Default handler budget, matching [`crate::limits::DEFAULT_HANDLER_TIMEOUT`].
pub const DEFAULT_HANDLER_MS: u64 = 2000;

/// Hard cap for `limits.handlerMs`.
///
/// Equal to the host default on purpose: `docs/02-architecture.md` §6.1 says a
/// project may tune the handler budget **down**, never above what the host is
/// willing to spend on one message. Raising the cap means changing this constant
/// *and* [`Limits::default`], in one commit, with the timeout tests re-measured.
pub const MAX_HANDLER_MS: u64 = 2000;

/// Default heap ceiling in MiB, matching [`crate::limits::DEFAULT_MEMORY_BYTES`].
pub const DEFAULT_HEAP_MB: u64 = 32;

/// Hard cap for `limits.heapMb` (`docs/02-architecture.md` §6.1).
pub const MAX_HEAP_MB: u64 = 64;

/// Default ceiling on a bot's unfinished jobs, matching
/// [`hbot_core::MAX_JOBS_PER_BOT`].
///
/// 缺省值与核心常量相同：清单不写这一项时，行为和引入这个开关之前完全一致。
pub const DEFAULT_MAX_PENDING_JOBS: u32 = hbot_core::MAX_JOBS_PER_BOT as u32;

/// Hard cap for `limits.maxPendingJobs`.
///
/// 允许调高到 1024（一个 bot 的作业表不会无限长，但批处理项目确实需要比 256 更深的
/// 队列）；再高就要求宿主侧的内存与磁盘预算，那是另一个设计，先不给。
pub const MAX_PENDING_JOBS: u32 = 1024;

/// Hard cap for `limits.quotaMb`（每 bot 在项目里累计可占用的 MiB）。
///
/// 与核心常量同值：清单能调小、不能调大。上界之外不是「再给一点」，而是
/// 「这已经不是 bot 的缓存，是用户自己的数据」—— 那该放项目外。
pub const MAX_FILE_QUOTA_MB: u64 = hbot_core::MAX_FILE_QUOTA_MB;

/// `limits.quotaMb` 的缺省值：**0 = 不限**（见 [`hbot_core::DEFAULT_FILE_QUOTA_MB`]）。
pub const DEFAULT_FILE_QUOTA_MB: u64 = hbot_core::DEFAULT_FILE_QUOTA_MB;

/// Reserved bot name used by [`scaffold`] when the caller has no better idea.
pub const FALLBACK_NAME: &str = "my-bot";

/// A parsed, validated `hbot.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Project name, shown in the IDE and used for log files. Required.
    pub name: String,
    /// Entry module, project-relative, `/`-separated. Defaults to `src/main.ts`.
    #[serde(
        default = "default_entry",
        serialize_with = "serialize_entry",
        deserialize_with = "deserialize_entry"
    )]
    pub entry: PathBuf,
    /// Which platform this bot connects to. Required.
    pub platform: PlatformSpec,
    /// Capability grants. Absent means "everything off".
    #[serde(default)]
    pub permissions: Permissions,
    /// Sandbox budget. Absent means [`DEFAULT_HANDLER_MS`] / [`DEFAULT_HEAP_MB`].
    #[serde(default)]
    pub limits: ManifestLimits,
    /// 能力声明（`docs/07-bot-runtime-blueprint.md` §3.2）。缺席 = 全关。
    #[serde(default)]
    pub capabilities: Capabilities,
    /// Bot 人设。角色库把它写回清单，核心在读清单时一并校验。
    ///
    /// 人设是**项目级**元数据，不是沙箱权限，也不改变能力闸；它只给 UI、Agent
    /// 草稿和消息处理器提供同一份身份描述。缺席 = 未设置。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<Persona>,
}

/// `hbot.json` 的 `persona` 块：角色库应用到项目后的持久化形状。
///
/// 所有字段都只做长度与空值校验，不解释业务含义；真正决定 Bot 能做什么的仍是
/// `capabilities` / `permissions`。`source` 保存角色卡 id，便于 UI 回显“来自哪张卡”。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Persona {
    /// 展示名，必填。
    pub name: String,
    /// 一句话职位，例如“售后值班助手”。
    #[serde(default)]
    pub title: String,
    /// 自我介绍 / 行为约束摘要。
    #[serde(default)]
    pub summary: String,
    /// 明确不做什么。
    #[serde(default)]
    pub boundaries: Vec<String>,
    /// 主要接入渠道（只做展示，不改变平台配置）。
    #[serde(default)]
    pub channels: Vec<String>,
    /// 检索标签。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 角色卡来源 id。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// 人设字段的硬上限。超过就拒绝写入，不做静默截断。
pub const MAX_PERSONA_NAME_CHARS: usize = 64;
pub const MAX_PERSONA_TITLE_CHARS: usize = 64;
pub const MAX_PERSONA_SUMMARY_CHARS: usize = 800;
pub const MAX_PERSONA_LIST_ITEMS: usize = 12;
pub const MAX_PERSONA_ITEM_CHARS: usize = 160;

/// 校验人设块；错误文本直接面向用户。
///
/// 单独暴露是为了让写入路径在**落盘前**就能拒绝非法内容，而不是先写坏
/// `hbot.json` 再靠下一次加载报错。
pub fn validate_persona(persona: &Persona) -> Result<(), String> {
    let name = persona.name.trim();
    if name.is_empty() {
        return Err("`persona.name` 不能为空".to_owned());
    }
    check_chars("persona.name", name, MAX_PERSONA_NAME_CHARS)?;
    check_chars(
        "persona.title",
        persona.title.trim(),
        MAX_PERSONA_TITLE_CHARS,
    )?;
    check_chars(
        "persona.summary",
        persona.summary.trim(),
        MAX_PERSONA_SUMMARY_CHARS,
    )?;
    for (field, values) in [
        ("persona.boundaries", &persona.boundaries),
        ("persona.channels", &persona.channels),
        ("persona.tags", &persona.tags),
    ] {
        if values.len() > MAX_PERSONA_LIST_ITEMS {
            return Err(format!(
                "`{field}` 最多 {MAX_PERSONA_LIST_ITEMS} 项，收到 {}",
                values.len()
            ));
        }
        for value in values {
            let value = value.trim();
            if value.is_empty() {
                return Err(format!("`{field}` 不允许空项"));
            }
            check_chars(field, value, MAX_PERSONA_ITEM_CHARS)?;
        }
    }
    if let Some(source) = persona.source.as_deref() {
        check_chars("persona.source", source.trim(), MAX_PERSONA_TITLE_CHARS)?;
    }
    Ok(())
}

fn check_chars(field: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!(
            "`{field}` 最多 {max} 个字符，收到 {}",
            value.chars().count()
        ));
    }
    Ok(())
}

/// 能力声明块。
///
/// **只列已经实现的能力。** 这份结构体带 `deny_unknown_fields`：把尚未实现的
/// 块（`events` / `egress` / `ai`）写进 `hbot.json` 会让项目**加载失败**，报
/// `unknown field`。这是故意的——一个"声明了但什么都不做"的字段会让人以为
/// 能力已经打开，而它其实静默无效，等真去调 `ctx.timer` 才发现没有。宁可当场
/// 拒绝，也不留一个看似生效的开关。
///
/// 与 `permissions` 的分工：`capabilities` 说"我要用哪一类能力"，
/// `permissions` 说"用的时候允许碰哪些具体的对手"（hosts、应用名、设备子能力）。
/// 两层都要过：声明了 `capabilities.state.kv` 不等于能读别人的数据，它只决定
/// `ctx.kv` 这个符号会不会出现在 `hbot.d.ts` 里。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    /// 状态能力（C2）：`kv` / `history`。
    #[serde(default)]
    pub state: StateCapabilities,
    /// 智能能力（C5）：`ctx.ai.complete`。
    #[serde(default)]
    pub ai: bool,
    /// 事件能力（C1）：`onSchedule(ctx, name)`（旧名 `onTimer`）的具名计划表。
    ///
    /// 与 `ai` / `state.kv` 不同，这里不是布尔而是**数组**：定时器必须有名字与规则，
    /// "true" 无法回答"几点触发"。空数组 = 没声明。
    #[serde(default)]
    pub timer: Vec<hbot_core::ScheduleSpec>,
    /// 后台作业（C4）：`ctx.jobs.enqueue(name, …)` 的具名作业类型表。
    ///
    /// 与 `timer` 同一个形状、同一个理由：作业类型必须有名字，还把预算与重试
    /// 次数一起写在这里，"true" 无法回答"跑多久、失败了还试不试"。
    /// 空数组 = 没声明 —— `ctx.jobs.enqueue` 会直接报 `HBOT_JOBS_NOT_DECLARED`，
    /// 而不是收下一个跑不起来的作业。
    #[serde(default)]
    pub jobs: Vec<hbot_core::JobSpec>,
    /// 出口能力（C3）：`ctx.send(conversationId, text, options?)`。
    ///
    /// 一个布尔就够：发到哪个会话由**调用点**决定（那是数据，不是声明）。
    /// 反过来说明「有没有权力主动发消息」才是清单该回答的问题 —— 它比 `reply`
    /// 大一级：`reply` 只能回到刚刚说话的那个会话，`send` 能开一个新对话。
    #[serde(default)]
    pub send: bool,
    /// 出口能力（C3）：`ctx.notify(text)` 的目标，**钉在清单里**。
    ///
    /// 与 `send` 相反：目标不来自参数，来自声明。这样「运维告警发给值班群」
    /// 这件事在代码里无从写错收件人，也不需要每次调用都查库。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify: Option<hbot_core::NotifyTarget>,
    /// 事件能力（C1）：`onWebhook(ctx)` 的入站路由表。
    ///
    /// 与 `timer` / `jobs` 同一个形状：每条路由都要有路径与密钥来源，
    /// "true" 无法回答"从哪条 URL 进、密钥在哪个环境变量"。空数组 = 没声明 ——
    /// 那时任何 `POST /hook/…` 都回 `HBOT_WEBHOOK_NOT_DECLARED`，而不是悄悄收下。
    #[serde(default)]
    pub webhook: Vec<hbot_core::WebhookRoute>,
    /// 群管动作（C6）：允许 `ctx.group.perform(...)` 执行的动作白名单。
    ///
    /// 不是布尔：踢人、禁言、撤回各自的风险不同，一个 `true` 会把整个平台后台
    /// 交出去。空数组 = 没声明 —— `ctx.group.perform` 会直接报
    /// `HBOT_GROUP_NOT_DECLARED`，而不是收下一个越权的动作。
    #[serde(default)]
    pub group: Vec<hbot_core::GroupActionKind>,
}

/// 状态能力（`docs/07` §5）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateCapabilities {
    /// `ctx.kv.*`：bot 级键值状态，走 SQLite，TTL 可选。
    #[serde(default)]
    pub kv: bool,
    /// `ctx.history(n)`：读本会话最近 n 条（含自己发过的），只读。
    #[serde(default)]
    pub history: bool,
    /// `ctx.sql.*`：每 bot 一套表（`docs/07` §5）。
    ///
    /// 表结构由项目的 `migrations/*.sql` 定义，**运行时禁 DDL** —— 所以这个布尔同时开两个口子：
    /// 启动时执行迁移、以及 handler 里的参数化读写。
    #[serde(default)]
    pub sql: bool,
    /// `ctx.files.*`：读写项目内的文件（`docs/07` §3.6）。
    ///
    /// 读写分开声明：只做导出的项目不该顺手拿到删除权限。路径只能是项目内的相对路径，
    /// 单次读写各有体积上限（见 `hbot_core::bot_file`）。
    #[serde(default)]
    pub files: hbot_core::FilesCapability,
    /// `ctx.session.*`：跨消息的多轮等待（`docs/07` §5.1）。
    ///
    /// 开着它项目才能 `ctx.session.prompt(...)` 注册一条等待、由下一条匹配消息
    /// 唤醒 `onResume`。缺省关：等待会跨重启存活，那是一个需要想清楚的状态。
    #[serde(default)]
    pub session: bool,
}

impl Capabilities {
    /// `ctx.kv` 是否可用（声明层判据；宿主装配再判一道）。
    #[must_use]
    pub fn kv(&self) -> bool {
        self.state.kv
    }

    /// `ctx.history` 是否可用（声明层判据；宿主装配再判一道）。
    #[must_use]
    pub fn history(&self) -> bool {
        self.state.history
    }

    /// `ctx.sql.*` 是否可用（声明层判据；宿主装配再判一道）。
    #[must_use]
    pub fn sql(&self) -> bool {
        self.state.sql
    }
    /// `ctx.files.*` 的声明（read / write 分开）。
    #[must_use]
    pub fn files(&self) -> hbot_core::FilesCapability {
        self.state.files
    }
    /// `ctx.session.*` 是否可用（声明层判据；宿主装配再判一道）。
    #[must_use]
    pub fn session(&self) -> bool {
        self.state.session
    }

    /// `ctx.ai.complete` 是否可用（声明层判据；宿主装配再判一道）。
    ///
    /// 注意这一层只回答"项目声明了要用模型"，不回答"宿主配了模型"：
    /// 没配就抛 `HBOT_AI_UNAVAILABLE`，两者分开报是为了让排障方向不同
    /// （改清单 还是 去设置里填 key）。
    #[must_use]
    pub fn ai(&self) -> bool {
        self.ai
    }

    /// 定时器计划表（`onTimer` 的 `name` 从这里来）。
    ///
    /// 返回空切片表示"没声明"——与 `state.kv` 那个布尔同一个语义：声明层只回答
    /// "项目要不要用定时器"，不回答"宿主能不能调度"（后者由 `TimerSlot` 装配回答）。
    #[must_use]
    pub fn timer(&self) -> &[hbot_core::ScheduleSpec] {
        &self.timer
    }

    /// 作业类型表（`ctx.jobs.enqueue` 的 `name` 从这里来）。
    ///
    /// 与 [`Self::timer`] 同一条分工：声明层只回答"项目要不要用后台作业"，
    /// 不回答"宿主能不能跑"（后者由 `hbot-code::jobs::JobSlot` 的装配回答，
    /// 再后面由 `hbot-rpc` 的作业循环回答）。
    #[must_use]
    pub fn jobs(&self) -> &[hbot_core::JobSpec] {
        &self.jobs
    }

    /// webhook 路由表（`onWebhook` 的路径与密钥来源从这里来）。
    ///
    /// 返回空切片表示"没声明"，与 `Self::timer` 同一语义：声明层只回答"项目要不要
    /// 被外部系统调用"，不回答"服务有没有在听"（后者由 `hbot-rpc` 的 `WebhookServer` 回答）。
    #[must_use]
    pub fn webhook(&self) -> &[hbot_core::WebhookRoute] {
        &self.webhook
    }

    /// `ctx.send` 是否可用（声明层判据；宿主装配再判一道）。
    #[must_use]
    pub fn send(&self) -> bool {
        self.send
    }

    /// `ctx.notify` 的目标（`None` = 没声明这个能力）。
    ///
    /// 返回的是引用：目标里有会话 ID，拷贝出去只会让两处各自演化。
    #[must_use]
    pub fn notify(&self) -> Option<&hbot_core::NotifyTarget> {
        self.notify.as_ref()
    }
}

/// The platform identifier that needs a forward WebSocket address (`ws`).
///
/// The manifest does **not** enumerate platforms: `kind` is an open string,
/// because "which platforms exist" is product knowledge, not core knowledge.
/// The one exception is this spelling, which the `ws` requirement is keyed on.
pub const ONE_BOT_KIND: &str = "onebot11";

/// 本地试跑平台的标识（`hbot-rpc` 的 `local` 适配器、示例项目与端到端测试都用它）。
///
/// 与 [`ONE_BOT_KIND`] 一样只是**一个拼写**，不是平台白名单：`hbot-code` 依旧不
/// 枚举平台，认识哪些平台由入口（`hbot check`、`bots.json` 的校验）自己决定。
pub const LOCAL_KIND: &str = "local";

/// The platform block of the manifest.
///
/// `kind` is deliberately a **string, not an enum**: adding a platform must not
/// require editing `hbot-code` (that would invert the dependency direction —
/// the sandbox core would have to know every platform product ever ships).
/// A platform identifier is metadata here, carried through untouched; which
/// values this build recognises is decided in `hbot check`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformSpec {
    /// Platform identifier, spelled the same as `bots.json`'s `platform`
    /// field: `"onebot11"` / `"qq_official"`.
    ///
    /// Not validated here — an unknown value parses fine, and `hbot check`
    /// reports it as a warning.
    pub kind: String,
    /// OneBot 11's forward WebSocket endpoint, e.g. `ws://127.0.0.1:3001`.
    ///
    /// **Only `onebot11` needs it.** QQ official has no address to put here:
    /// its gateway URL is discovered through the `/gateway` API. A `ws` on any
    /// other platform is tolerated (a hand-written draft must not be refused)
    /// and `hbot check` says it will be ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ws: Option<String>,
}

/// Capability grants. An absent field means "not granted".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    /// Hosts `http.get` may reach. Empty = no network at all.
    ///
    /// Read by [`crate::permissions::authorize`] through
    /// [`crate::HttpConfig::from_manifest`]; the semantics of one entry (exact
    /// host, `*.subdomain`, `host:port`, `*`) are documented on
    /// [`crate::permissions`].
    #[serde(default)]
    pub http: Vec<String>,

    /// 设备能力（C6）。`None` = 没有任何设备能力，`ctx.device` 上不会长出符号。
    ///
    /// **这只是第一层闸**：清单声明 ≠ 被允许。真正的放行还要宿主设置
    /// （`<data_dir>/device.json`）与一个限时设备会话，三层缺一层就拒。
    /// 见 `docs/09-device-capability.md` §4。
    #[serde(default)]
    pub device: Option<DevicePermissions>,
}

/// 清单里的设备授权声明（第一层闸）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DevicePermissions {
    /// 声明的子能力（`screen` / `ocr` / `input` / `window` / `clipboard`）。
    ///
    /// 空数组 = 声明了 `device` 块但没要任何子能力 —— 与 `None` 等价，但保留它
    /// 是为了让"我以后要加"有地方写，也为了让 `deny_unknown_fields` 能抓拼写错。
    /// 不认识的名字在这里就报错，不留到运行时。
    #[serde(default)]
    pub sub: Vec<DeviceCapability>,

    /// 请求的应用白名单（进程映像名，大小写不敏感）。
    ///
    /// 这是**提议**：宿主设置里也会有一份，两者的交集才生效
    /// （Agent 不能靠改清单给自己加应用）。
    #[serde(default)]
    pub apps: Vec<String>,
}

/// The `limits` block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestLimits {
    /// Handler wall-clock budget in milliseconds.
    #[serde(default = "default_handler_ms", rename = "handlerMs")]
    pub handler_ms: u64,
    /// Isolate heap ceiling in MiB.
    #[serde(default = "default_heap_mb", rename = "heapMb")]
    pub heap_mb: u64,
    /// Ceiling on this bot's unfinished jobs (`pending` + `running`).
    ///
    /// 满了之后 `ctx.jobs.enqueue` 报 `HBOT_JOBS_FULL`：有上界才叫背压，没上界就是
    /// 「跑到内存/磁盘满才开始丢」。缺省 [`DEFAULT_MAX_PENDING_JOBS`]。
    #[serde(default = "default_max_pending_jobs", rename = "maxPendingJobs")]
    pub max_pending_jobs: u32,
    /// Ceiling on the bytes this bot may occupy inside the project, in MiB.
    ///
    /// **0 = 不限**（缺省）。这一项与上面三项的缺省口径不同：写文件在没有配额时
    /// 本来就是项目根里的普通操作，给所有既有项目突然加硬上限会让「昨天还能跑的
    /// bot 今天报 `HBOT_FILE_QUOTA`」。要配额的项目显式写 `limits.quotaMb`。
    ///
    /// 与单次写上限（`hbot_core::MAX_FILE_WRITE_BYTES`）不是一回事：那个管「这一次
    /// 写了多少」，这个管「所有文件加起来占多少」。
    #[serde(default = "default_file_quota_mb", rename = "quotaMb")]
    pub quota_mb: u64,
}

impl Default for ManifestLimits {
    fn default() -> Self {
        Self {
            handler_ms: DEFAULT_HANDLER_MS,
            heap_mb: DEFAULT_HEAP_MB,
            max_pending_jobs: DEFAULT_MAX_PENDING_JOBS,
            quota_mb: DEFAULT_FILE_QUOTA_MB,
        }
    }
}

/// What [`scaffold`] created, relative to the project directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaffoldReport {
    /// The project directory.
    pub dir: PathBuf,
    /// Files created, project-relative and `/`-separated, in creation order.
    pub files: Vec<String>,
}

fn default_entry() -> PathBuf {
    PathBuf::from(DEFAULT_ENTRY)
}

const fn default_handler_ms() -> u64 {
    DEFAULT_HANDLER_MS
}

const fn default_heap_mb() -> u64 {
    DEFAULT_HEAP_MB
}

const fn default_max_pending_jobs() -> u32 {
    DEFAULT_MAX_PENDING_JOBS
}

const fn default_file_quota_mb() -> u64 {
    DEFAULT_FILE_QUOTA_MB
}

/// Render a path the way the manifest spells it: `/` separators, no `\\`.
fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn serialize_entry<S: serde::Serializer>(entry: &Path, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&path_text(entry))
}

fn deserialize_entry<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<PathBuf, D::Error> {
    let raw = String::deserialize(deserializer)?;
    Ok(PathBuf::from(raw))
}

impl Manifest {
    /// The entry module as a `/`-separated project-relative module name.
    ///
    /// This is what [`crate::compile::Compiler::compile_project_with_entry`] and
    /// the QuickJS resolver use as a module id.
    #[must_use]
    pub fn entry_name(&self) -> String {
        path_text(&self.entry)
    }

    /// The sandbox budget this project asked for, validated against the host
    /// caps.
    #[must_use]
    pub fn sandbox_limits(&self) -> Limits {
        Limits::from(&self.limits)
    }

    /// Check the parsed manifest against the project directory.
    ///
    /// Public so command handlers can validate an in-memory edit **before** writing
    /// it back; `load` already runs this after parsing.
    pub fn validate(&self, dir: &Path) -> Result<(), CodeError> {
        let manifest_path = dir.join(MANIFEST_FILE);

        if self.name.trim().is_empty() {
            return Err(invalid(&manifest_path, "`name` 不能为空"));
        }

        // The platform block: `kind` is open metadata (any spelling parses),
        // but the `ws` contract is keyed on it. Only `onebot11` connects over a
        // forward WebSocket; every other platform discovers its endpoint (QQ
        // official does it through `/gateway`), so a `ws` there is a draft
        // leftover to be ignored, not an error.
        if self.platform.kind.trim().is_empty() {
            return Err(invalid(&manifest_path, "`platform.kind` 不能为空"));
        }
        if self.platform.kind == ONE_BOT_KIND {
            let ws = self.platform.ws.as_deref().unwrap_or_default();
            if ws.trim().is_empty() {
                return Err(invalid(
                    &manifest_path,
                    "`platform.kind` 为 \"onebot11\" 时 `platform.ws` 必填且不能为空\
                     （OneBot 11 通过正向 WS 连接）",
                ));
            }
            if !ws.starts_with("ws://") && !ws.starts_with("wss://") {
                return Err(invalid(
                    &manifest_path,
                    format!("`platform.ws` 必须是 ws:// 或 wss:// 开头，收到 '{ws}'"),
                ));
            }
        }

        self.limits.validate(&manifest_path)?;

        if let Some(persona) = &self.persona {
            validate_persona(persona).map_err(|message| {
                invalid(&manifest_path, format!("`persona` 不合法：{message}"))
            })?;
        }

        // 定时器计划：声明写错在**加载时**就报，不等到第一次触发才静默不动。
        // 校验逻辑只有一份，在 `hbot-core::bot_timer::validate_schedules`。
        hbot_core::validate_schedules(&self.capabilities.timer).map_err(|error| {
            invalid(
                &manifest_path,
                format!("`capabilities.timer` 不合法：{error}"),
            )
        })?;

        // 作业类型表：与定时器同一个判据顺序、同一个理由（写错就在加载时报，
        // 不等到第一次入队才静默不动）。校验只有一份，在
        // `hbot-core::bot_jobs::validate_specs`。
        // 通知目标在加载时就校验，不留到第一次 `ctx.notify`：清单写错类型
        // 的后果是发给另一个人，那不该在半夜第一次告警时才暴露。
        if let Some(target) = &self.capabilities.notify {
            hbot_core::validate_notify_target(target).map_err(|error| {
                crate::error::CodeError::ManifestInvalid {
                    path: manifest_path.to_path_buf(),
                    message: format!("`capabilities.notify` 不合法：{error}"),
                }
            })?;
        }
        hbot_core::validate_specs(&self.capabilities.jobs).map_err(|error| {
            invalid(
                &manifest_path,
                format!("`capabilities.jobs` 不合法：{error}"),
            )
        })?;

        // webhook 路由：路径、密钥环境变量名、重复、数量全在这一份判据里
        // （`hbot-core::bot_webhook::validate_routes`）。写错就在加载时报 —— 等到第一次
        // 请求才发现，症状是「外部系统一直 401」或「一直 404」，两种都指向错误的方向。
        hbot_core::validate_routes(&self.capabilities.webhook).map_err(|error| {
            invalid(
                &manifest_path,
                format!("`capabilities.webhook` 不合法：{error}"),
            )
        })?;

        // The entry is a module id inside the project, never a path on the host.
        // Rejecting components rather than canonicalizing keeps this a pure
        // function of the manifest text (no filesystem race, testable anywhere).
        if self.entry.as_os_str().is_empty() {
            return Err(invalid(&manifest_path, "`entry` 不能为空"));
        }
        for component in self.entry.components() {
            match component {
                Component::Normal(_) | Component::CurDir => {}
                Component::ParentDir => {
                    return Err(invalid(
                        &manifest_path,
                        format!("`entry` 不允许 `..`，收到 '{}'", self.entry_name()),
                    ));
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(invalid(
                        &manifest_path,
                        format!("`entry` 必须是项目内相对路径，收到 '{}'", self.entry_name()),
                    ));
                }
            }
        }
        let entry_path = dir.join(&self.entry);
        if !entry_path.is_file() {
            return Err(invalid(
                &manifest_path,
                format!("`entry` 指向的文件不存在：{}", self.entry_name()),
            ));
        }

        Ok(())
    }
}

impl ManifestLimits {
    /// 这个 bot 在项目里累计可占用的字节数；`0` = 不限。
    ///
    /// 换算只在这里做一次：runtime 层拿到的是字节，不自己乘 1024（两处换算迟早分叉）。
    #[must_use]
    pub fn file_quota_bytes(&self) -> u64 {
        hbot_core::quota_bytes_from_mb(self.quota_mb)
    }

    fn validate(&self, manifest_path: &Path) -> Result<(), CodeError> {
        if self.handler_ms == 0 || self.handler_ms > MAX_HANDLER_MS {
            return Err(invalid(
                manifest_path,
                format!(
                    "`limits.handlerMs` 必须在 1..={MAX_HANDLER_MS} 之间，收到 {}；\
                     超过宿主硬上限直接报错，不做静默压缩",
                    self.handler_ms
                ),
            ));
        }
        if self.max_pending_jobs == 0 || self.max_pending_jobs > MAX_PENDING_JOBS {
            return Err(invalid(
                manifest_path,
                format!(
                    "`limits.maxPendingJobs` 必须在 1..={MAX_PENDING_JOBS} 之间，收到 {}；\
                     超过宿主硬上限直接报错，不做静默压缩",
                    self.max_pending_jobs
                ),
            ));
        }
        // 配额的上界是 1 GiB，下界是 0 —— 0 在这里**是合法值**（= 不限），与上面三项
        // 「0 视为非法」相反。所以判据只判上界，别顺手抄成 `== 0 ||`。
        if self.quota_mb > MAX_FILE_QUOTA_MB {
            return Err(invalid(
                manifest_path,
                format!(
                    "`limits.quotaMb` 必须 <= {MAX_FILE_QUOTA_MB}，收到 {}；\
                     超过宿主硬上限直接报错，不做静默压缩（0 表示不限）",
                    self.quota_mb
                ),
            ));
        }
        if self.heap_mb == 0 || self.heap_mb > MAX_HEAP_MB {
            return Err(invalid(
                manifest_path,
                format!(
                    "`limits.heapMb` 必须在 1..={MAX_HEAP_MB} 之间，收到 {}；\
                     超过宿主硬上限直接报错，不做静默压缩",
                    self.heap_mb
                ),
            ));
        }
        Ok(())
    }
}

impl From<&ManifestLimits> for Limits {
    /// Map manifest limits onto the sandbox budget.
    ///
    /// Clamps as a last resort: values that went through [`load`] are already
    /// range-checked, so the clamp only matters for a `ManifestLimits` built by
    /// hand (tests, future callers). Clamping here is strictly safer than
    /// trusting the caller.
    fn from(limits: &ManifestLimits) -> Self {
        let handler_ms = limits.handler_ms.clamp(1, MAX_HANDLER_MS);
        let heap_mb = limits.heap_mb.clamp(1, MAX_HEAP_MB);
        let memory_bytes = usize::try_from(heap_mb.saturating_mul(1024 * 1024))
            .unwrap_or(Limits::default().memory_bytes);
        Limits::new()
            .with_handler_timeout(Duration::from_millis(handler_ms))
            .with_memory_bytes(memory_bytes)
    }
}

impl From<ManifestLimits> for Limits {
    fn from(limits: ManifestLimits) -> Self {
        Self::from(&limits)
    }
}

fn invalid(path: &Path, message: impl Into<String>) -> CodeError {
    CodeError::ManifestInvalid {
        path: path.to_owned(),
        message: message.into(),
    }
}

/// Read and validate `<dir>/hbot.json`.
///
/// # Errors
///
/// * [`CodeError::ManifestMissing`] — no manifest in `dir`;
/// * [`CodeError::ManifestSyntax`] — not valid JSON, with line/column;
/// * [`CodeError::ManifestInvalid`] — valid JSON that breaks the contract;
/// * [`CodeError::Io`] — the file exists but cannot be read.
pub fn load(dir: &Path) -> Result<Manifest, CodeError> {
    let path = dir.join(MANIFEST_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            return Err(CodeError::ManifestMissing { path });
        }
        Err(source) => return Err(CodeError::Io { path, source }),
    };

    let manifest: Manifest = serde_json::from_str(&text).map_err(|error| {
        let line = u32::try_from(error.line()).unwrap_or(0);
        let column = u32::try_from(error.column()).unwrap_or(0);
        if error.is_data() {
            // Syntactically fine, semantically wrong (unknown field, missing
            // field, wrong type): report it as a contract violation. serde's
            // message already names the field.
            CodeError::ManifestInvalid {
                path: path.clone(),
                message: format!("{error}（第 {line} 行第 {column} 列）"),
            }
        } else {
            CodeError::ManifestSyntax {
                path: path.clone(),
                line,
                column,
                message: error.to_string(),
            }
        }
    })?;

    manifest.validate(dir)?;
    Ok(manifest)
}

/// Create a minimal, compilable project skeleton in `dir`.
///
/// Writes: `hbot.json`, `tsconfig.json`, `hbot.d.ts`, `AGENTS.md`, `.gitignore`,
/// `src/main.ts` — in that order, so a failure part-way can be rolled back by
/// deleting exactly what was written.
///
/// **Never overwrites.** If any target already exists the whole call fails with
/// [`CodeError::Scaffold`] and nothing is written: a half-scaffolded project is
/// worse than a refusal, and "merge into an existing project" is a separate
/// feature (`hbot new --force` would be an explicit future CLI flag).
///
/// The generated manifest is an **OneBot 11** project (`platform.kind` =
/// `"onebot11"`, placeholder `ws`) because that is the reasonable default for a
/// new bot. To make a QQ official project instead, change `platform.kind` to
/// `"qq_official"` and delete `ws` — the connection settings (`appId` /
/// `clientSecret`) live in `bots.json`, not in this file.
///
/// # Errors
///
/// [`CodeError::Scaffold`] when a target exists or writing fails.
pub fn scaffold(dir: &Path, name: &str) -> Result<ScaffoldReport, CodeError> {
    let name = if name.trim().is_empty() {
        FALLBACK_NAME
    } else {
        name.trim()
    };

    let files: Vec<(String, String)> = vec![
        (MANIFEST_FILE.to_owned(), manifest_skeleton(name)?),
        ("tsconfig.json".to_owned(), TSCONFIG.to_owned()),
        (dts::HOST_DTS_FILE.to_owned(), dts::host_dts().to_owned()),
        ("AGENTS.md".to_owned(), agents_skeleton().to_owned()),
        (".gitignore".to_owned(), GITIGNORE.to_owned()),
        (ENTRY_MODULE.to_owned(), main_skeleton().to_owned()),
        ("src/basic.ts".to_owned(), basic_skeleton().to_owned()),
    ];
    write_files(dir, &files)
}

/// 已支持的模板 id 列表。
///
/// 与 `apps/web/src/features/studio/studio-catalog.ts` 的 11 张模板卡一一对应。
/// 所有模板生成的都是一条**可运行的本地文本 Bot**：不具备语音/多智能体等宿主
/// 之外能力的模板会在 `src/main.ts` 注释里写明边界，不伪造不存在的 API。
pub const TEMPLATE_IDS: [&str; 11] = [
    "chat",
    "agent",
    "workflow",
    "game",
    "voice",
    "multi-agent",
    "community",
    "embedded",
    "realtime",
    "stream",
    "node",
];

/// 首批 Bot 类型 preset。preset 是**组合层**：基础模板 + 功能包 bundle +
/// 能力声明 + 人设 + 默认配置，不 fork 一份 `src/main.ts`。
pub const PRESET_IDS: [&str; 20] = [
    "community-admin",
    "community-fun",
    "community-moderator",
    "support-kb",
    "utility-query",
    "game-economy",
    "game-community",
    "feed-push",
    "ai-companion",
    "workflow-approval",
    "commerce-sales",
    "hr-helpdesk",
    "it-helpdesk",
    "education-tutor",
    "booking-desk",
    "content-creator",
    "crm-desk",
    "recruiting-desk",
    "live-ops",
    "voice-agent",
];

/// `templates/presets/<id>.json` 的反序列化形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PresetManifest {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub base_template: String,
    pub feature_bundle: String,
    #[serde(default)]
    pub target_platforms: Vec<String>,
    #[serde(default)]
    pub verified_platforms: Vec<String>,
    #[serde(default)]
    pub persona: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub default_config: serde_json::Value,
}

/// `templates/bundles/<id>.json`：只列功能包 id 和 always 路由，不复制源码。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeatureBundle {
    pub id: String,
    pub name: String,
    pub features: Vec<String>,
    #[serde(default)]
    pub always: Vec<String>,
}

const PRESET_SOURCES: &[(&str, &str)] = &[
    (
        "community-admin",
        include_str!("../templates/presets/community-admin.json"),
    ),
    (
        "community-fun",
        include_str!("../templates/presets/community-fun.json"),
    ),
    (
        "community-moderator",
        include_str!("../templates/presets/community-moderator.json"),
    ),
    (
        "support-kb",
        include_str!("../templates/presets/support-kb.json"),
    ),
    (
        "utility-query",
        include_str!("../templates/presets/utility-query.json"),
    ),
    (
        "game-economy",
        include_str!("../templates/presets/game-economy.json"),
    ),
    (
        "game-community",
        include_str!("../templates/presets/game-community.json"),
    ),
    (
        "feed-push",
        include_str!("../templates/presets/feed-push.json"),
    ),
    (
        "ai-companion",
        include_str!("../templates/presets/ai-companion.json"),
    ),
    (
        "workflow-approval",
        include_str!("../templates/presets/workflow-approval.json"),
    ),
    (
        "commerce-sales",
        include_str!("../templates/presets/commerce-sales.json"),
    ),
    (
        "hr-helpdesk",
        include_str!("../templates/presets/hr-helpdesk.json"),
    ),
    (
        "it-helpdesk",
        include_str!("../templates/presets/it-helpdesk.json"),
    ),
    (
        "education-tutor",
        include_str!("../templates/presets/education-tutor.json"),
    ),
    (
        "booking-desk",
        include_str!("../templates/presets/booking-desk.json"),
    ),
    (
        "content-creator",
        include_str!("../templates/presets/content-creator.json"),
    ),
    (
        "crm-desk",
        include_str!("../templates/presets/crm-desk.json"),
    ),
    (
        "recruiting-desk",
        include_str!("../templates/presets/recruiting-desk.json"),
    ),
    (
        "live-ops",
        include_str!("../templates/presets/live-ops.json"),
    ),
    (
        "voice-agent",
        include_str!("../templates/presets/voice-agent.json"),
    ),
];

const BUNDLE_SOURCES: &[(&str, &str)] = &[
    (
        "community-core",
        include_str!("../templates/bundles/community-core.json"),
    ),
    (
        "community-fun-core",
        include_str!("../templates/bundles/community-fun-core.json"),
    ),
    (
        "community-moderation-core",
        include_str!("../templates/bundles/community-moderation-core.json"),
    ),
    (
        "support-core",
        include_str!("../templates/bundles/support-core.json"),
    ),
    (
        "utility-core",
        include_str!("../templates/bundles/utility-core.json"),
    ),
    (
        "game-core",
        include_str!("../templates/bundles/game-core.json"),
    ),
    (
        "game-community-core",
        include_str!("../templates/bundles/game-community-core.json"),
    ),
    (
        "feed-core",
        include_str!("../templates/bundles/feed-core.json"),
    ),
    (
        "companion-core",
        include_str!("../templates/bundles/companion-core.json"),
    ),
    (
        "workflow-core",
        include_str!("../templates/bundles/workflow-core.json"),
    ),
    (
        "commerce-core",
        include_str!("../templates/bundles/commerce-core.json"),
    ),
    (
        "helpdesk-core",
        include_str!("../templates/bundles/helpdesk-core.json"),
    ),
    (
        "education-core",
        include_str!("../templates/bundles/education-core.json"),
    ),
    (
        "booking-core",
        include_str!("../templates/bundles/booking-core.json"),
    ),
    (
        "creator-core",
        include_str!("../templates/bundles/creator-core.json"),
    ),
    (
        "crm-core",
        include_str!("../templates/bundles/crm-core.json"),
    ),
    (
        "recruiting-core",
        include_str!("../templates/bundles/recruiting-core.json"),
    ),
    (
        "live-core",
        include_str!("../templates/bundles/live-core.json"),
    ),
    (
        "voice-core",
        include_str!("../templates/bundles/voice-core.json"),
    ),
];

fn scaffold_error(dir: &Path, message: impl Into<String>) -> CodeError {
    CodeError::Scaffold {
        path: dir.to_owned(),
        message: message.into(),
    }
}

/// 读取 preset 元数据；id 必须在 [`PRESET_IDS`] 中。
pub fn load_preset(id: &str) -> Result<PresetManifest, CodeError> {
    let source = PRESET_SOURCES
        .iter()
        .find(|(candidate, _)| *candidate == id)
        .map(|(_, source)| *source)
        .ok_or_else(|| {
            scaffold_error(
                Path::new("preset.json"),
                format!(
                    "未知 preset `{id}`；可用 preset：{}",
                    PRESET_IDS.join(" / ")
                ),
            )
        })?;
    let preset: PresetManifest = serde_json::from_str(source).map_err(|error| {
        scaffold_error(
            Path::new("preset.json"),
            format!("preset `{id}` 解析失败：{error}"),
        )
    })?;
    if !TEMPLATE_IDS.contains(&preset.base_template.as_str()) {
        return Err(scaffold_error(
            Path::new("preset.json"),
            format!(
                "preset `{id}` 的 baseTemplate `{}` 不在模板列表中",
                preset.base_template
            ),
        ));
    }
    Ok(preset)
}

fn load_bundle(id: &str) -> Result<FeatureBundle, CodeError> {
    let source = BUNDLE_SOURCES
        .iter()
        .find(|(candidate, _)| *candidate == id)
        .map(|(_, source)| *source)
        .ok_or_else(|| {
            scaffold_error(
                Path::new("preset.json"),
                format!("未知 feature bundle `{id}`"),
            )
        })?;
    let bundle: FeatureBundle = serde_json::from_str(source).map_err(|error| {
        scaffold_error(
            Path::new("preset.json"),
            format!("feature bundle `{id}` 解析失败：{error}"),
        )
    })?;
    if bundle.features.is_empty() {
        return Err(scaffold_error(
            Path::new("preset.json"),
            format!("feature bundle `{id}` 至少需要一个功能包"),
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for feature in &bundle.features {
        if !seen.insert(feature) {
            return Err(scaffold_error(
                Path::new("preset.json"),
                format!("feature bundle `{id}` 重复列出功能包 `{feature}`"),
            ));
        }
    }
    for feature in &bundle.always {
        if !bundle.features.contains(feature) {
            return Err(scaffold_error(
                Path::new("preset.json"),
                format!("feature bundle `{id}` 的 always `{feature}` 不在 features 中"),
            ));
        }
    }
    Ok(bundle)
}

/// 生成一个 preset 项目。所有文件一次列出再交给 [`write_files`]，失败时能整体回滚。
pub fn scaffold_preset(
    dir: &Path,
    name: &str,
    preset_id: &str,
) -> Result<ScaffoldReport, CodeError> {
    let preset = load_preset(preset_id)?;
    let mut bundle = load_bundle(&preset.feature_bundle)?;
    // 平台基线：所有 preset 至少带 basic（ping / 关于 / 我的ID）。
    // 不在每个 bundle 里重复声明，避免新增 bundle 时漏掉；已有声明则保持原顺序。
    if !bundle.features.iter().any(|feature| feature == "basic") {
        bundle.features.insert(0, "basic".to_owned());
    }
    let name = if name.trim().is_empty() {
        FALLBACK_NAME
    } else {
        name.trim()
    };
    let preset_json = serde_json::to_string_pretty(&preset)
        .map_err(|error| scaffold_error(dir, format!("序列化 preset 失败：{error}")))?;

    let mut files: Vec<(String, String)> = vec![
        (
            MANIFEST_FILE.to_owned(),
            preset_manifest_skeleton(name, &preset)?,
        ),
        ("tsconfig.json".to_owned(), TSCONFIG.to_owned()),
        (dts::HOST_DTS_FILE.to_owned(), dts::host_dts().to_owned()),
        (
            "AGENTS.md".to_owned(),
            preset_agents_skeleton(&preset, &bundle),
        ),
        (".gitignore".to_owned(), GITIGNORE.to_owned()),
        (
            ENTRY_MODULE.to_owned(),
            preset_main_skeleton(&preset, &bundle)?,
        ),
        ("src/basic.ts".to_owned(), basic_skeleton().to_owned()),
        ("preset.json".to_owned(), preset_json + "\n"),
    ];
    files.extend(preset_feature_files(&preset, &bundle)?);
    write_files(dir, &files)
}

fn preset_manifest_skeleton(name: &str, preset: &PresetManifest) -> Result<String, CodeError> {
    let mut capabilities = template_capabilities(&preset.base_template)?;
    for capability in &preset.capabilities {
        apply_preset_capability(&mut capabilities, capability)?;
    }
    let persona = Persona {
        name: preset.name.clone(),
        title: preset.summary.clone(),
        summary: preset.persona.clone(),
        boundaries: vec![
            "不自动执行踢人、禁言等破坏性动作，除非用户显式配置并授权".to_owned(),
            "不编造未配置的数据、价格、时效或外部系统状态".to_owned(),
        ],
        channels: preset.target_platforms.clone(),
        tags: vec!["preset".to_owned(), preset.id.clone()],
        source: Some(format!("preset:{}", preset.id)),
    };
    validate_persona(&persona).map_err(|message| {
        scaffold_error(
            Path::new(MANIFEST_FILE),
            format!("preset `{}` 的人设不合法：{message}", preset.id),
        )
    })?;
    serialize_manifest(Manifest {
        name: name.to_owned(),
        entry: default_entry(),
        platform: PlatformSpec {
            kind: "local".to_owned(),
            ws: None,
        },
        permissions: Permissions::default(),
        limits: ManifestLimits::default(),
        capabilities,
        persona: Some(persona),
    })
}

fn apply_preset_capability(
    capabilities: &mut Capabilities,
    capability: &str,
) -> Result<(), CodeError> {
    match capability {
        "state.kv" => capabilities.state.kv = true,
        "state.history" => capabilities.state.history = true,
        "state.sql" => capabilities.state.sql = true,
        "state.files" => capabilities.state.files.read = true,
        "state.files.write" => capabilities.state.files.write = true,
        "state.session" => capabilities.state.session = true,
        "ai" => capabilities.ai = true,
        "send" => capabilities.send = true,
        _ => {
            if let Some(action) = capability.strip_prefix("group.") {
                let kind = hbot_core::GroupActionKind::parse(action).ok_or_else(|| {
                    scaffold_error(
                        Path::new("preset.json"),
                        format!("未知群管能力 `{capability}`"),
                    )
                })?;
                if !capabilities.group.contains(&kind) {
                    capabilities.group.push(kind);
                }
                return Ok(());
            }
            return Err(scaffold_error(
                Path::new("preset.json"),
                format!("未知 preset 能力 `{capability}`"),
            ));
        }
    }
    Ok(())
}

fn preset_feature_files(
    preset: &PresetManifest,
    bundle: &FeatureBundle,
) -> Result<Vec<(String, String)>, CodeError> {
    let all: Vec<&(&str, &str)> = community_feature_files()
        .iter()
        .chain(starter_feature_files().iter())
        .collect();
    let mut files = Vec::new();
    for feature in &bundle.features {
        let prefix = format!("src/features/{feature}/");
        let matched: Vec<_> = all
            .iter()
            .filter(|(relative, _)| relative.starts_with(&prefix))
            .collect();
        if matched.is_empty() {
            return Err(scaffold_error(
                Path::new("preset.json"),
                format!("preset `{}` 的功能包 `{feature}` 没有找到源文件", preset.id),
            ));
        }
        for (relative, contents) in matched {
            files.push(((*relative).to_owned(), (*contents).to_owned()));
        }
    }
    Ok(files)
}

fn preset_main_skeleton(
    preset: &PresetManifest,
    bundle: &FeatureBundle,
) -> Result<String, CodeError> {
    let mut imports = String::new();
    let mut routed = Vec::new();
    let mut always = Vec::new();
    for feature in &bundle.features {
        let ident = js_ident(feature);
        imports.push_str(&format!("import {ident} from './features/{feature}';\n"));
        routed.push(ident.clone());
        if bundle.always.contains(feature) {
            always.push(ident);
        }
    }
    let routed = routed.join(", ");
    let always = always.join(", ");
    // 只有把群管包放进 always 的 preset 才需要群事件；其它 preset 保持默认 false，
    // 不因为生成器统一升级就让客服/陪伴/直播类 handler 收到空文本通知。
    let group_events = if bundle.always.iter().any(|feature| *feature == "admin") {
        "  // 社区群管包（admin）要用入群/退群/戳一戳/撤回等事件；老项目不写\n\
         // 这一项时宿主默认不投递群事件，避免“一条消息回一句”的 handler 被通知刷屏。\n\
         groupEvents: true,\n"
    } else {
        ""
    };
    Ok(format!(
        "// 由 `{presetId}` preset 生成：显式 import 选中的功能包，宿主只按 commands 路由。\n\
         // 新增玩法 = 新建 `src/features/<id>/` + 在这里 import；不要改成动态加载。\n\
         import {{ defineBot, type FeatureModule }} from 'hbot';\n\
         {imports}\n\
         const ROUTED: FeatureModule[] = [{routed}];\n\
         const ALWAYS: FeatureModule[] = [{always}];\n\n\
         export default defineBot({{\n\
         {group_events}\
           async onMessage(ctx) {{\n\
             const text = (ctx.text ?? '').trim();\n\
             // 群事件（入群/退群/申请/戳一戳/撤回）没有文本，但仍要交给 always 包；\n\
             // 只有普通消息才按“空文本无附件”提前返回。\n\
             const isMessage = (ctx.eventType ?? 'message') === 'message';\n\
             if (isMessage && text.length === 0 && (ctx.attachments?.length ?? 0) === 0) return;\n\n\
             // 命令已经被宿主路由到唯一一个功能包；这里只负责调用它。\n\
             if (ctx.command) {{\n\
               const feature = ROUTED.find((item) => item.id === ctx.command?.featureId);\n\
               if (feature) await feature.onMessage(ctx);\n\
               return;\n\
             }}\n\n\
             // 无命令消息只交给 always 包（客服 / 陪伴 / 风控等）。\n\
             for (const feature of ALWAYS) {{\n\
               if (!ctx.feature.enabled(feature.id)) continue;\n\
               await feature.onMessage(ctx);\n\
             }}\n\
           }},\n\
         }});\n",
        presetId = preset.id,
    ))
}

fn js_ident(feature: &str) -> String {
    let sanitized: String = feature
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    format!("f_{sanitized}")
}

fn preset_agents_skeleton(preset: &PresetManifest, bundle: &FeatureBundle) -> String {
    let mut text = agents_skeleton().to_owned();
    text.push_str(&format!(
        "\n## Preset：{}（`{}`）\n\n\
         {}\n\n\
         基础模板：`{}`；功能包 bundle：`{}`。\n\
         功能包：{}。\n\
         路由：命令由宿主按 `feature.json.commands` 分发；无命令消息只交给 always 包（{}）。\n\n\
         - `preset.json` 是生成时的组合元数据副本；`hbot.json` 才是运行时真源。\n\
         - 能力声明已按实际功能包合并；删掉功能包时也要同步删掉 `hbot.json` 里不再使用的能力。\n\
         - 破坏性群管动作默认没有打开；需要时先声明 `capabilities.group`，再在功能包里显式调用。\n\
         - 改完先跑 `hbot check`，再按目标平台做一次入站/出站冒烟。\n",
        preset.name,
        preset.id,
        preset.summary,
        preset.base_template,
        preset.feature_bundle,
        bundle.features.join(" / "),
        if bundle.always.is_empty() {
            "无".to_owned()
        } else {
            bundle.always.join(" / ")
        },
    ));
    text
}

/// 从模板脚手架一个项目。未知模板 id 直接报 `Scaffold` 错误，不退回默认模板。
///
/// 模板只影响 `hbot.json` 的能力声明与 `src/main.ts` 的起始代码；其余文件与
/// [`scaffold`] 相同，仍然**从不覆盖**已有文件。
pub fn scaffold_template(
    dir: &Path,
    name: &str,
    template: &str,
) -> Result<ScaffoldReport, CodeError> {
    if !TEMPLATE_IDS.contains(&template) {
        return Err(CodeError::Scaffold {
            path: dir.to_owned(),
            message: format!(
                "未知模板 `{template}`；可用模板：{}",
                TEMPLATE_IDS.join(" / ")
            ),
        });
    }
    let name = if name.trim().is_empty() {
        FALLBACK_NAME
    } else {
        name.trim()
    };

    let mut files: Vec<(String, String)> = vec![
        (
            MANIFEST_FILE.to_owned(),
            template_manifest_skeleton(name, template)?,
        ),
        ("tsconfig.json".to_owned(), TSCONFIG.to_owned()),
        (dts::HOST_DTS_FILE.to_owned(), dts::host_dts().to_owned()),
        ("AGENTS.md".to_owned(), template_agents_skeleton(template)),
        (".gitignore".to_owned(), GITIGNORE.to_owned()),
        (ENTRY_MODULE.to_owned(), template_main_skeleton(template)),
        ("src/basic.ts".to_owned(), basic_skeleton().to_owned()),
    ];
    if template == "chat" {
        files.push((CHAT_KB_FILE.to_owned(), chat_kb_skeleton().to_owned()));
    }
    if template == "community" {
        for (relative, contents) in community_feature_files() {
            files.push(((*relative).to_owned(), (*contents).to_owned()));
        }
    }
    if template == "workflow" {
        files.push((
            WORKFLOW_FLOW_FILE.to_owned(),
            workflow_flow_skeleton().to_owned(),
        ));
    }
    write_files(dir, &files)
}

fn write_files(dir: &Path, files: &[(String, String)]) -> Result<ScaffoldReport, CodeError> {
    // Phase 1: refuse before touching the disk.
    for (relative, _) in files {
        let target = dir.join(relative);
        if target.exists() {
            return Err(CodeError::Scaffold {
                path: target,
                message: "目标已存在，拒绝覆盖；请换一个空目录，或先手工删除该文件".to_owned(),
            });
        }
    }

    // Phase 2: create, remembering what we made so a failure can be undone.
    let mut created_files: Vec<String> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    match ensure_dirs(dir) {
        Ok(made) => created_dirs.extend(made),
        Err((path, source)) => {
            rollback(dir, &created_files, &created_dirs);
            return Err(CodeError::Scaffold {
                path,
                message: format!("创建目录失败：{source}"),
            });
        }
    }

    for (relative, contents) in files {
        let target = dir.join(relative);
        if let Some(parent) = target.parent() {
            match ensure_dirs(parent) {
                Ok(made) => created_dirs.extend(made),
                Err((path, source)) => {
                    rollback(dir, &created_files, &created_dirs);
                    return Err(CodeError::Scaffold {
                        path,
                        message: format!("创建目录失败：{source}"),
                    });
                }
            }
        }
        match fs::write(&target, contents) {
            Ok(()) => created_files.push(relative.clone()),
            Err(source) => {
                rollback(dir, &created_files, &created_dirs);
                return Err(CodeError::Scaffold {
                    path: target,
                    message: format!("写入失败：{source}"),
                });
            }
        }
    }

    Ok(ScaffoldReport {
        dir: dir.to_owned(),
        files: created_files,
    })
}

/// Create `path` and its missing parents, returning only the directories this
/// call actually created (shallow → deep) so [`rollback`] can remove exactly
/// those and never an ancestor the user already had.
fn ensure_dirs(path: &Path) -> Result<Vec<PathBuf>, (PathBuf, std::io::Error)> {
    let mut missing = Vec::new();
    let mut current = Some(path);
    while let Some(directory) = current {
        if directory.exists() {
            break;
        }
        missing.push(directory.to_path_buf());
        current = directory.parent();
    }
    fs::create_dir_all(path).map_err(|source| (path.to_path_buf(), source))?;
    // `missing` is deep → shallow; rollback pops in reverse, so store shallow → deep.
    missing.reverse();
    Ok(missing)
}

/// Delete what a failed [`scaffold`] managed to create, best effort.
///
/// `AGENTS.md` forbids empty `catch`: a failed rollback is reported, not ignored.
fn rollback(dir: &Path, files: &[String], dirs: &[PathBuf]) {
    for relative in files.iter().rev() {
        let path = dir.join(relative);
        if let Err(error) = fs::remove_file(&path) {
            tracing::warn!(path = %path.display(), %error, "scaffold 回滚未能删除文件");
        }
    }
    for directory in dirs.iter().rev() {
        if let Err(error) = fs::remove_dir(directory) {
            tracing::warn!(path = %directory.display(), %error, "scaffold 回滚未能删除目录");
        }
    }
}

fn manifest_skeleton(name: &str) -> Result<String, CodeError> {
    let manifest = Manifest {
        name: name.to_owned(),
        entry: default_entry(),
        platform: PlatformSpec {
            kind: ONE_BOT_KIND.to_owned(),
            ws: Some("ws://127.0.0.1:3001".to_owned()),
        },
        permissions: Permissions::default(),
        limits: ManifestLimits::default(),
        capabilities: Capabilities::default(),
        persona: None,
    };
    serialize_manifest(manifest)
}

/// 模板清单：平台固定为 `local`（新项目自带 `bots.json` 的 local 条目，
/// `project_create` 后立刻能启动）。
///
/// 能力声明按模板起始代码**实际调用**来写：chat/agent 用历史与模型，community
/// 用 kv + 最近 50 条历史（`chatcount`），workflow/game/stream 用 kv，
/// embedded 只用 `conversationId` 与 `reply`，其余模板只用 `reply` 与 `log`。
fn template_manifest_skeleton(name: &str, template: &str) -> Result<String, CodeError> {
    let capabilities = template_capabilities(template)?;
    let manifest = Manifest {
        name: name.to_owned(),
        entry: default_entry(),
        platform: PlatformSpec {
            kind: "local".to_owned(),
            ws: None,
        },
        permissions: Permissions::default(),
        limits: ManifestLimits::default(),
        capabilities,
        persona: None,
    };
    serialize_manifest(manifest)
}

fn template_capabilities(template: &str) -> Result<Capabilities, CodeError> {
    if !TEMPLATE_IDS.contains(&template) {
        return Err(scaffold_error(
            Path::new(MANIFEST_FILE),
            format!(
                "未知模板 `{template}`；可用模板：{}",
                TEMPLATE_IDS.join(" / ")
            ),
        ));
    }
    let mut capabilities = Capabilities::default();
    match template {
        "chat" => {
            capabilities.state.history = true;
            capabilities.state.kv = true;
            capabilities.ai = true;
            // 管理员会话由项目清单钉死；模板留占位符，真实项目必须替换。
            capabilities.notify = Some(hbot_core::NotifyTarget {
                conversation: "REPLACE_WITH_ADMIN_CONVERSATION_ID".to_owned(),
                kind: hbot_core::ConversationKind::Group,
            });
        }
        "agent" => capabilities.ai = true,
        "workflow" | "game" | "stream" => {
            capabilities.state.kv = true;
        }
        "community" => {
            capabilities.state.kv = true;
            // `chatcount` 读本会话最近 50 条历史；模板的能力声明必须跟实际调用一致。
            capabilities.state.history = true;
        }
        // voice / multi-agent / realtime / node：宿主没有对应传输或编排能力，
        // 模板只生成文本骨架，不声明不存在的 capability。
        _ => {}
    }
    Ok(capabilities)
}

fn serialize_manifest(manifest: Manifest) -> Result<String, CodeError> {
    let mut text =
        serde_json::to_string_pretty(&manifest).map_err(|error| CodeError::Scaffold {
            path: PathBuf::from(MANIFEST_FILE),
            message: format!("序列化清单失败：{error}"),
        })?;
    text.push('\n');
    Ok(text)
}

fn agents_skeleton() -> &'static str {
    include_str!("../templates/project/AGENTS.md")
}

fn template_agents_skeleton(template: &str) -> String {
    let mut text = agents_skeleton().to_owned();
    text.push_str(&format!(
        "\n## 模板：{template}\n\n\
         这是模板生成的**可运行文本骨架**，不是完整业务实现。\n\
         宿主没有的能力（语音传输、多智能体编排、Node 运行时等）不会因为选了模板就出现；\n\
         需要时先加插件/适配器，再改 `src/main.ts`。\n"
    ));
    if template == "chat" {
        text.push_str(
            "\n## chat 模板额外说明\n\n\
             - `src/kb.ts` 是 20 条示例 FAQ；真实项目请替换成自己的知识库。\n\
             - 发 `/转人工` 或命中投诉/账号安全/验证码等关键词时，会写一条 KV 工单并进入人工状态。\n\
             - `hbot.json` 的 `capabilities.notify.conversation` 默认是占位符，必须换成管理员群/会话 ID；\n\
               未替换时通知会失败，但工单仍会落库。\n\
             - 工单键是 `ticket:<conversationId>`，人工状态键是 `handoff:<conversationId>`；\n\
               发 `/结束人工` 会把工单标成 `closed` 并清掉人工状态，工单本身保留 7 天供工坊查看。\n",
        );
    }
    if template == "community" {
        text.push_str(
            "\n## community 模板额外说明\n\n\
             - 群聊默认沉默：只有宿主路由到功能包的命令、同一会话每分钟第 6 条消息、或命中风控词时才回复。\n\
             - 八十八个示例功能包，完整清单在 `src/features/`；常用入口：`system` 帮助菜单、\n\
               `checkin` 签到/我的、`rules` 群规、`guard` 风控提醒、`keyword` 关键词回复、\n\
               `dice` 掷骰、`draw` 抽卡、`rank` 积分/财富排行、`poll` 投票、`quote` 语录、\n\
               `pick` 帮我选、`translate` 翻译（默认关闭）、`guess` 猜数字、`fortune` 今日运势、\n\
               `weather` 天气（默认关闭，需 `permissions.http`）、`music` 点歌（默认关闭，\n\
               需允许 `music.163.com`）、`rss` 订阅（默认关闭，需允许目标站点）；\n\
               `src/main.ts` 显式 import，宿主不动态加载功能包。\n\
             - `feature.json` 的 `commands` 由宿主路由，`ctx.command` 说明是谁的命令；\n\
               `rateLimit` 是宿主级滑动一分钟限流，命中时根本不进入功能包。\n\
             - `ctx.feature.config(id)` 是本会话配置；签到读 `pointsPerDay`（默认 3，夹到 0–100）；\n\
               `guard` 读 `words` 覆盖默认风控词，最多 50 个。\n\
             - `translate` 默认关闭，且需要项目已配置模型能力；打开前先补 `hbot.json` 的 AI 配置，\n\
               否则只会回「翻译失败」。\n\
             - `weather` 默认关闭；打开前把 `permissions.http` 加上 `wttr.in`，否则会回授权失败。\n\
             - `music` 默认关闭；打开前把 `permissions.http` 加上 `music.163.com`。\n\
             - `rss` 默认关闭；打开前把 `permissions.http` 加上目标站点；它只读一次，不定时轮询。\n\
             - `github` / `bilibiliparse` / `warframeapi` 默认关闭；打开前分别允许\n\
               `api.github.com` / `api.bilibili.com` / `api.warframestat.us`。\n\
             - `bilibili` / `steam` / `ygocdb` / `ygotrade` 默认关闭；打开前分别允许\n\
               `api.bilibili.com` / `store.steampowered.com` / `db.ygoprodeck.com`。\n\
             - `bilicover` 默认关闭；除 `permissions.http` 允许 `api.bilibili.com` 与封面域名\n\
               （如 `i1.hdslb.com`）外，还需要 `capabilities.send` 才能把封面发出来。\n\
             - `ymgal` 默认关闭；在功能配置里填月幕 OAuth 的 `clientId` / `clientSecret`，\n\
               并允许 `www.ymgal.games` 与 `cdn.ymgal.games`；只有非限制级条目才发封面。\n\
             - `kokomi` 默认关闭；打开前允许 `enka.network`。它只读公开角色橱窗的\n\
               玩家名片、成就与深渊摘要，不渲染完整面板图，也不需要米游社 Cookie。\n\
             - `movies` / `minecraftobserver` 默认关闭；打开前分别允许\n\
               `m.maoyan.com` / `api.mcsrvstat.us`；两者都是单次查询，不做定时推送。\n\
             - 风控只做「提醒 + KV 记录」，不会自动踢人/禁言；需要群管时显式调用\n\
               `ctx.group.perform`，并先在 `hbot.json` 声明 `capabilities.group`。\n\
             - `/签到` 和 `/我的` 用 `points:<conversationId>:<senderId>` 记积分，\n\
               签到标记按 `checkin:<conversationId>:<senderId>:<date>` 隔离；\n\
               `streak:<conversationId>:<senderId>` 记连续天数，每连续 7 天额外 +7 分。\n\
             - `/晚安` / `/早安` / `/睡眠` 用 `sleep:` 存当前记录，用 `sleep-history:`\n\
               存最近 7 次已结算时长并显示平均。\n\
             - 刷屏计数键是 `rate:<conversationId>:<senderId>:<minute>`，命中记录键是 `risk:<conversationId>:<senderId>`。\n",
        );
    }
    if template == "workflow" {
        text.push_str(
            "\n## workflow 模板额外说明\n\n\
             - 办理状态机：`/办理` → 选类型 → 称呼 → 手机号 → 事项 → `/确认`；\n\
               状态在 `flow:<conversationId>:<senderId>`，TTL 2 小时。\n\
             - 提交时同时写 `ticket:<conversationId>`（工坊「人工工单」可见）和\n\
               `request:<id>`（含完整槽位与状态，保留 30 天供审计）；`/撤销` 把最近一笔标成 `cancelled`。\n\
             - 管理员审批写接口没有实现：工坊面板只读，真实项目需要自己接审批端。\n\
             - 示例用 11 位手机号做联系方式；真实项目按隐私与合规要求替换字段。\n",
        );
    }
    if template == "game" {
        text.push_str(
            "\n## game 模板额外说明\n\n\
             - 这是文本猜数字，不是实时对战/设备控制/外挂：宿主没有相应能力时不要假装有。\n\
             - 对局在 `game:<conversationId>:<senderId>`，TTL 1 小时；战绩在\n\
               `stats:<conversationId>:<senderId>`，永久保留。\n\
             - `/猜` 只接受 1-100 的整数；5 次机会，猜中按次数给分。\n\
             - 结算用 `ctx.kv.setMany` 一次写对局结果与战绩，再删对局；重放同一消息不会重复加分。\n",
        );
    }
    text
}

fn template_main_skeleton(template: &str) -> String {
    match template {
        "chat" => include_str!("../templates/main/chat.ts"),
        "agent" => include_str!("../templates/main/agent.ts"),
        "workflow" => include_str!("../templates/main/workflow.ts"),
        "game" => include_str!("../templates/main/game.ts"),
        "voice" => include_str!("../templates/main/voice.ts"),
        "multi-agent" => include_str!("../templates/main/multi-agent.ts"),
        "community" => include_str!("../templates/main/community.ts"),
        "embedded" => include_str!("../templates/main/embedded.ts"),
        "realtime" => include_str!("../templates/main/realtime.ts"),
        "stream" => include_str!("../templates/main/stream.ts"),
        _ => include_str!("../templates/main/node.ts"),
    }
    .to_owned()
}

fn chat_kb_skeleton() -> &'static str {
    include_str!("../templates/chat/kb.ts")
}

/// `community` 模板附带的功能包：清单 + 实现，全部是可复制示例。
///
/// 这些文件与普通项目代码同权：宿主不内置它们，删掉某个目录就等于删掉那个玩法。
fn community_feature_files() -> &'static [(&'static str, &'static str)] {
    &[
        (
            "src/features/system/feature.json",
            include_str!("../templates/features/system/feature.json"),
        ),
        (
            "src/features/system/index.ts",
            include_str!("../templates/features/system/index.ts"),
        ),
        (
            "src/features/checkin/feature.json",
            include_str!("../templates/features/checkin/feature.json"),
        ),
        (
            "src/features/checkin/index.ts",
            include_str!("../templates/features/checkin/index.ts"),
        ),
        (
            "src/features/rules/feature.json",
            include_str!("../templates/features/rules/feature.json"),
        ),
        (
            "src/features/rules/index.ts",
            include_str!("../templates/features/rules/index.ts"),
        ),
        (
            "src/features/guard/feature.json",
            include_str!("../templates/features/guard/feature.json"),
        ),
        (
            "src/features/guard/index.ts",
            include_str!("../templates/features/guard/index.ts"),
        ),
        (
            "src/features/keyword/feature.json",
            include_str!("../templates/features/keyword/feature.json"),
        ),
        (
            "src/features/keyword/index.ts",
            include_str!("../templates/features/keyword/index.ts"),
        ),
        (
            "src/features/dice/feature.json",
            include_str!("../templates/features/dice/feature.json"),
        ),
        (
            "src/features/dice/index.ts",
            include_str!("../templates/features/dice/index.ts"),
        ),
        (
            "src/features/draw/feature.json",
            include_str!("../templates/features/draw/feature.json"),
        ),
        (
            "src/features/draw/index.ts",
            include_str!("../templates/features/draw/index.ts"),
        ),
        (
            "src/features/rank/feature.json",
            include_str!("../templates/features/rank/feature.json"),
        ),
        (
            "src/features/rank/index.ts",
            include_str!("../templates/features/rank/index.ts"),
        ),
        (
            "src/features/translate/feature.json",
            include_str!("../templates/features/translate/feature.json"),
        ),
        (
            "src/features/translate/index.ts",
            include_str!("../templates/features/translate/index.ts"),
        ),
        (
            "src/features/quote/feature.json",
            include_str!("../templates/features/quote/feature.json"),
        ),
        (
            "src/features/quote/index.ts",
            include_str!("../templates/features/quote/index.ts"),
        ),
        (
            "src/features/pick/feature.json",
            include_str!("../templates/features/pick/feature.json"),
        ),
        (
            "src/features/pick/index.ts",
            include_str!("../templates/features/pick/index.ts"),
        ),
        (
            "src/features/poll/feature.json",
            include_str!("../templates/features/poll/feature.json"),
        ),
        (
            "src/features/poll/index.ts",
            include_str!("../templates/features/poll/index.ts"),
        ),
        (
            "src/features/guess/feature.json",
            include_str!("../templates/features/guess/feature.json"),
        ),
        (
            "src/features/guess/index.ts",
            include_str!("../templates/features/guess/index.ts"),
        ),
        (
            "src/features/fortune/feature.json",
            include_str!("../templates/features/fortune/feature.json"),
        ),
        (
            "src/features/fortune/index.ts",
            include_str!("../templates/features/fortune/index.ts"),
        ),
        (
            "src/features/weather/feature.json",
            include_str!("../templates/features/weather/feature.json"),
        ),
        (
            "src/features/weather/index.ts",
            include_str!("../templates/features/weather/index.ts"),
        ),
        (
            "src/features/music/feature.json",
            include_str!("../templates/features/music/feature.json"),
        ),
        (
            "src/features/music/index.ts",
            include_str!("../templates/features/music/index.ts"),
        ),
        (
            "src/features/rss/feature.json",
            include_str!("../templates/features/rss/feature.json"),
        ),
        (
            "src/features/rss/index.ts",
            include_str!("../templates/features/rss/index.ts"),
        ),
        (
            "src/features/tarot/feature.json",
            include_str!("../templates/features/tarot/feature.json"),
        ),
        (
            "src/features/tarot/index.ts",
            include_str!("../templates/features/tarot/index.ts"),
        ),
        (
            "src/features/poker/feature.json",
            include_str!("../templates/features/poker/feature.json"),
        ),
        (
            "src/features/poker/index.ts",
            include_str!("../templates/features/poker/index.ts"),
        ),
        (
            "src/features/wordle/feature.json",
            include_str!("../templates/features/wordle/feature.json"),
        ),
        (
            "src/features/wordle/index.ts",
            include_str!("../templates/features/wordle/index.ts"),
        ),
        (
            "src/features/chatcount/feature.json",
            include_str!("../templates/features/chatcount/feature.json"),
        ),
        (
            "src/features/chatcount/index.ts",
            include_str!("../templates/features/chatcount/index.ts"),
        ),
        (
            "src/features/sleep_manage/feature.json",
            include_str!("../templates/features/sleep_manage/feature.json"),
        ),
        (
            "src/features/sleep_manage/index.ts",
            include_str!("../templates/features/sleep_manage/index.ts"),
        ),
        (
            "src/features/drift_bottle/feature.json",
            include_str!("../templates/features/drift_bottle/feature.json"),
        ),
        (
            "src/features/drift_bottle/index.ts",
            include_str!("../templates/features/drift_bottle/index.ts"),
        ),
        (
            "src/features/handou/feature.json",
            include_str!("../templates/features/handou/feature.json"),
        ),
        (
            "src/features/handou/index.ts",
            include_str!("../templates/features/handou/index.ts"),
        ),
        (
            "src/features/joke/feature.json",
            include_str!("../templates/features/joke/feature.json"),
        ),
        (
            "src/features/joke/index.ts",
            include_str!("../templates/features/joke/index.ts"),
        ),
        (
            "src/features/omikuji/feature.json",
            include_str!("../templates/features/omikuji/feature.json"),
        ),
        (
            "src/features/omikuji/index.ts",
            include_str!("../templates/features/omikuji/index.ts"),
        ),
        (
            "src/features/chrev/feature.json",
            include_str!("../templates/features/chrev/feature.json"),
        ),
        (
            "src/features/chrev/index.ts",
            include_str!("../templates/features/chrev/index.ts"),
        ),
        (
            "src/features/word_count/feature.json",
            include_str!("../templates/features/word_count/feature.json"),
        ),
        (
            "src/features/word_count/index.ts",
            include_str!("../templates/features/word_count/index.ts"),
        ),
        (
            "src/features/dish/feature.json",
            include_str!("../templates/features/dish/feature.json"),
        ),
        (
            "src/features/dish/index.ts",
            include_str!("../templates/features/dish/index.ts"),
        ),
        (
            "src/features/reborn/feature.json",
            include_str!("../templates/features/reborn/feature.json"),
        ),
        (
            "src/features/reborn/index.ts",
            include_str!("../templates/features/reborn/index.ts"),
        ),
        (
            "src/features/cpstory/feature.json",
            include_str!("../templates/features/cpstory/feature.json"),
        ),
        (
            "src/features/cpstory/index.ts",
            include_str!("../templates/features/cpstory/index.ts"),
        ),
        (
            "src/features/chouxianghua/feature.json",
            include_str!("../templates/features/chouxianghua/feature.json"),
        ),
        (
            "src/features/chouxianghua/index.ts",
            include_str!("../templates/features/chouxianghua/index.ts"),
        ),
        (
            "src/features/breakrepeat/feature.json",
            include_str!("../templates/features/breakrepeat/feature.json"),
        ),
        (
            "src/features/breakrepeat/index.ts",
            include_str!("../templates/features/breakrepeat/index.ts"),
        ),
        (
            "src/features/thesaurus/feature.json",
            include_str!("../templates/features/thesaurus/feature.json"),
        ),
        (
            "src/features/thesaurus/index.ts",
            include_str!("../templates/features/thesaurus/index.ts"),
        ),
        (
            "src/features/kfccrazythursday/feature.json",
            include_str!("../templates/features/kfccrazythursday/feature.json"),
        ),
        (
            "src/features/kfccrazythursday/index.ts",
            include_str!("../templates/features/kfccrazythursday/index.ts"),
        ),
        (
            "src/features/kokomi/feature.json",
            include_str!("../templates/features/kokomi/feature.json"),
        ),
        (
            "src/features/kokomi/index.ts",
            include_str!("../templates/features/kokomi/index.ts"),
        ),
        (
            "src/features/tiangou/feature.json",
            include_str!("../templates/features/tiangou/feature.json"),
        ),
        (
            "src/features/tiangou/index.ts",
            include_str!("../templates/features/tiangou/index.ts"),
        ),
        (
            "src/features/crypter/feature.json",
            include_str!("../templates/features/crypter/feature.json"),
        ),
        (
            "src/features/crypter/index.ts",
            include_str!("../templates/features/crypter/index.ts"),
        ),
        (
            "src/features/drawlots/feature.json",
            include_str!("../templates/features/drawlots/feature.json"),
        ),
        (
            "src/features/drawlots/index.ts",
            include_str!("../templates/features/drawlots/index.ts"),
        ),
        (
            "src/features/emozi/feature.json",
            include_str!("../templates/features/emozi/feature.json"),
        ),
        (
            "src/features/emozi/index.ts",
            include_str!("../templates/features/emozi/index.ts"),
        ),
        (
            "src/features/emojimix/feature.json",
            include_str!("../templates/features/emojimix/feature.json"),
        ),
        (
            "src/features/emojimix/index.ts",
            include_str!("../templates/features/emojimix/index.ts"),
        ),
        (
            "src/features/tracemoe/feature.json",
            include_str!("../templates/features/tracemoe/feature.json"),
        ),
        (
            "src/features/tracemoe/index.ts",
            include_str!("../templates/features/tracemoe/index.ts"),
        ),
        (
            "src/features/mcfish/feature.json",
            include_str!("../templates/features/mcfish/feature.json"),
        ),
        (
            "src/features/mcfish/index.ts",
            include_str!("../templates/features/mcfish/index.ts"),
        ),
        (
            "src/features/minecraftobserver/feature.json",
            include_str!("../templates/features/minecraftobserver/feature.json"),
        ),
        (
            "src/features/minecraftobserver/index.ts",
            include_str!("../templates/features/minecraftobserver/index.ts"),
        ),
        (
            "src/features/movies/feature.json",
            include_str!("../templates/features/movies/feature.json"),
        ),
        (
            "src/features/movies/index.ts",
            include_str!("../templates/features/movies/index.ts"),
        ),
        (
            "src/features/nihongo/feature.json",
            include_str!("../templates/features/nihongo/feature.json"),
        ),
        (
            "src/features/nihongo/index.ts",
            include_str!("../templates/features/nihongo/index.ts"),
        ),
        (
            "src/features/wallet/feature.json",
            include_str!("../templates/features/wallet/feature.json"),
        ),
        (
            "src/features/wallet/index.ts",
            include_str!("../templates/features/wallet/index.ts"),
        ),
        (
            "src/features/hyaku/feature.json",
            include_str!("../templates/features/hyaku/feature.json"),
        ),
        (
            "src/features/hyaku/index.ts",
            include_str!("../templates/features/hyaku/index.ts"),
        ),
        (
            "src/features/book_review/feature.json",
            include_str!("../templates/features/book_review/feature.json"),
        ),
        (
            "src/features/book_review/index.ts",
            include_str!("../templates/features/book_review/index.ts"),
        ),
        (
            "src/features/b14/feature.json",
            include_str!("../templates/features/b14/feature.json"),
        ),
        (
            "src/features/b14/index.ts",
            include_str!("../templates/features/b14/index.ts"),
        ),
        (
            "src/features/base64gua/feature.json",
            include_str!("../templates/features/base64gua/feature.json"),
        ),
        (
            "src/features/base64gua/index.ts",
            include_str!("../templates/features/base64gua/index.ts"),
        ),
        (
            "src/features/baseamasiro/feature.json",
            include_str!("../templates/features/baseamasiro/feature.json"),
        ),
        (
            "src/features/baseamasiro/index.ts",
            include_str!("../templates/features/baseamasiro/index.ts"),
        ),
        (
            "src/features/hitokoto/feature.json",
            include_str!("../templates/features/hitokoto/feature.json"),
        ),
        (
            "src/features/hitokoto/index.ts",
            include_str!("../templates/features/hitokoto/index.ts"),
        ),
        (
            "src/features/nbnhhsh/feature.json",
            include_str!("../templates/features/nbnhhsh/feature.json"),
        ),
        (
            "src/features/nbnhhsh/index.ts",
            include_str!("../templates/features/nbnhhsh/index.ts"),
        ),
        (
            "src/features/vtb_quotation/feature.json",
            include_str!("../templates/features/vtb_quotation/feature.json"),
        ),
        (
            "src/features/vtb_quotation/index.ts",
            include_str!("../templates/features/vtb_quotation/index.ts"),
        ),
        (
            "src/features/github/feature.json",
            include_str!("../templates/features/github/feature.json"),
        ),
        (
            "src/features/github/index.ts",
            include_str!("../templates/features/github/index.ts"),
        ),
        (
            "src/features/bilibiliparse/feature.json",
            include_str!("../templates/features/bilibiliparse/feature.json"),
        ),
        (
            "src/features/bilibiliparse/index.ts",
            include_str!("../templates/features/bilibiliparse/index.ts"),
        ),
        (
            "src/features/warframeapi/feature.json",
            include_str!("../templates/features/warframeapi/feature.json"),
        ),
        (
            "src/features/warframeapi/index.ts",
            include_str!("../templates/features/warframeapi/index.ts"),
        ),
        (
            "src/features/bilibili/feature.json",
            include_str!("../templates/features/bilibili/feature.json"),
        ),
        (
            "src/features/bilibili/index.ts",
            include_str!("../templates/features/bilibili/index.ts"),
        ),
        (
            "src/features/bilicover/feature.json",
            include_str!("../templates/features/bilicover/feature.json"),
        ),
        (
            "src/features/bilicover/index.ts",
            include_str!("../templates/features/bilicover/index.ts"),
        ),
        (
            "src/features/steam/feature.json",
            include_str!("../templates/features/steam/feature.json"),
        ),
        (
            "src/features/steam/index.ts",
            include_str!("../templates/features/steam/index.ts"),
        ),
        (
            "src/features/ygocdb/feature.json",
            include_str!("../templates/features/ygocdb/feature.json"),
        ),
        (
            "src/features/ygocdb/index.ts",
            include_str!("../templates/features/ygocdb/index.ts"),
        ),
        (
            "src/features/ygotrade/feature.json",
            include_str!("../templates/features/ygotrade/feature.json"),
        ),
        (
            "src/features/ygotrade/index.ts",
            include_str!("../templates/features/ygotrade/index.ts"),
        ),
        (
            "src/features/ymgal/feature.json",
            include_str!("../templates/features/ymgal/feature.json"),
        ),
        (
            "src/features/ymgal/index.ts",
            include_str!("../templates/features/ymgal/index.ts"),
        ),
        (
            "src/features/ahsai/feature.json",
            include_str!("../templates/features/ahsai/feature.json"),
        ),
        (
            "src/features/ahsai/index.ts",
            include_str!("../templates/features/ahsai/index.ts"),
        ),
        (
            "src/features/aiimage/feature.json",
            include_str!("../templates/features/aiimage/feature.json"),
        ),
        (
            "src/features/aiimage/index.ts",
            include_str!("../templates/features/aiimage/index.ts"),
        ),
        (
            "src/features/airecord/feature.json",
            include_str!("../templates/features/airecord/feature.json"),
        ),
        (
            "src/features/airecord/index.ts",
            include_str!("../templates/features/airecord/index.ts"),
        ),
        (
            "src/features/alipayvoice/feature.json",
            include_str!("../templates/features/alipayvoice/feature.json"),
        ),
        (
            "src/features/alipayvoice/index.ts",
            include_str!("../templates/features/alipayvoice/index.ts"),
        ),
        (
            "src/features/animetrace/feature.json",
            include_str!("../templates/features/animetrace/feature.json"),
        ),
        (
            "src/features/animetrace/index.ts",
            include_str!("../templates/features/animetrace/index.ts"),
        ),
        (
            "src/features/baiduaudit/feature.json",
            include_str!("../templates/features/baiduaudit/feature.json"),
        ),
        (
            "src/features/baiduaudit/index.ts",
            include_str!("../templates/features/baiduaudit/index.ts"),
        ),
        (
            "src/features/bilibilipush/feature.json",
            include_str!("../templates/features/bilibilipush/feature.json"),
        ),
        (
            "src/features/bilibilipush/index.ts",
            include_str!("../templates/features/bilibilipush/index.ts"),
        ),
        (
            "src/features/danbooru/feature.json",
            include_str!("../templates/features/danbooru/feature.json"),
        ),
        (
            "src/features/danbooru/index.ts",
            include_str!("../templates/features/danbooru/index.ts"),
        ),
        (
            "src/features/event/feature.json",
            include_str!("../templates/features/event/feature.json"),
        ),
        (
            "src/features/event/index.ts",
            include_str!("../templates/features/event/index.ts"),
        ),
        (
            "src/features/font/feature.json",
            include_str!("../templates/features/font/feature.json"),
        ),
        (
            "src/features/font/index.ts",
            include_str!("../templates/features/font/index.ts"),
        ),
        (
            "src/features/gif/feature.json",
            include_str!("../templates/features/gif/feature.json"),
        ),
        (
            "src/features/gif/index.ts",
            include_str!("../templates/features/gif/index.ts"),
        ),
        (
            "src/features/guessmusic/feature.json",
            include_str!("../templates/features/guessmusic/feature.json"),
        ),
        (
            "src/features/guessmusic/index.ts",
            include_str!("../templates/features/guessmusic/index.ts"),
        ),
        (
            "src/features/hs/feature.json",
            include_str!("../templates/features/hs/feature.json"),
        ),
        (
            "src/features/hs/index.ts",
            include_str!("../templates/features/hs/index.ts"),
        ),
        (
            "src/features/jandan/feature.json",
            include_str!("../templates/features/jandan/feature.json"),
        ),
        (
            "src/features/jandan/index.ts",
            include_str!("../templates/features/jandan/index.ts"),
        ),
        (
            "src/features/jptingroom/feature.json",
            include_str!("../templates/features/jptingroom/feature.json"),
        ),
        (
            "src/features/jptingroom/index.ts",
            include_str!("../templates/features/jptingroom/index.ts"),
        ),
        (
            "src/features/midicreate/feature.json",
            include_str!("../templates/features/midicreate/feature.json"),
        ),
        (
            "src/features/midicreate/index.ts",
            include_str!("../templates/features/midicreate/index.ts"),
        ),
        (
            "src/features/novel/feature.json",
            include_str!("../templates/features/novel/feature.json"),
        ),
        (
            "src/features/novel/index.ts",
            include_str!("../templates/features/novel/index.ts"),
        ),
        (
            "src/features/pig/feature.json",
            include_str!("../templates/features/pig/feature.json"),
        ),
        (
            "src/features/pig/index.ts",
            include_str!("../templates/features/pig/index.ts"),
        ),
        (
            "src/features/qzone/feature.json",
            include_str!("../templates/features/qzone/feature.json"),
        ),
        (
            "src/features/qzone/index.ts",
            include_str!("../templates/features/qzone/index.ts"),
        ),
        (
            "src/features/realcugan/feature.json",
            include_str!("../templates/features/realcugan/feature.json"),
        ),
        (
            "src/features/realcugan/index.ts",
            include_str!("../templates/features/realcugan/index.ts"),
        ),
        (
            "src/features/saucenao/feature.json",
            include_str!("../templates/features/saucenao/feature.json"),
        ),
        (
            "src/features/saucenao/index.ts",
            include_str!("../templates/features/saucenao/index.ts"),
        ),
        (
            "src/features/shindan/feature.json",
            include_str!("../templates/features/shindan/feature.json"),
        ),
        (
            "src/features/shindan/index.ts",
            include_str!("../templates/features/shindan/index.ts"),
        ),
        (
            "src/features/wantquotes/feature.json",
            include_str!("../templates/features/wantquotes/feature.json"),
        ),
        (
            "src/features/wantquotes/index.ts",
            include_str!("../templates/features/wantquotes/index.ts"),
        ),
        (
            "src/features/wtf/feature.json",
            include_str!("../templates/features/wtf/feature.json"),
        ),
        (
            "src/features/wtf/index.ts",
            include_str!("../templates/features/wtf/index.ts"),
        ),
    ]
}

/// preset 专属的起步功能包。与 `community` 的 88 个示例包分开维护：
/// 前者是组合层新增的骨架，后者保持全量兼容；preset 生成时按 bundle 只复制需要的目录。
fn starter_feature_files() -> &'static [(&'static str, &'static str)] {
    &[
        (
            "src/features/basic/feature.json",
            include_str!("../templates/features/basic/feature.json"),
        ),
        (
            "src/features/basic/index.ts",
            include_str!("../templates/features/basic/index.ts"),
        ),
        (
            "src/features/admin/feature.json",
            include_str!("../templates/features/admin/feature.json"),
        ),
        (
            "src/features/admin/index.ts",
            include_str!("../templates/features/admin/index.ts"),
        ),
        (
            "src/features/support/feature.json",
            include_str!("../templates/features/support/feature.json"),
        ),
        (
            "src/features/support/index.ts",
            include_str!("../templates/features/support/index.ts"),
        ),
        (
            "src/features/tools/feature.json",
            include_str!("../templates/features/tools/feature.json"),
        ),
        (
            "src/features/tools/index.ts",
            include_str!("../templates/features/tools/index.ts"),
        ),
        (
            "src/features/shop/feature.json",
            include_str!("../templates/features/shop/feature.json"),
        ),
        (
            "src/features/shop/index.ts",
            include_str!("../templates/features/shop/index.ts"),
        ),
        (
            "src/features/feed/feature.json",
            include_str!("../templates/features/feed/feature.json"),
        ),
        (
            "src/features/feed/index.ts",
            include_str!("../templates/features/feed/index.ts"),
        ),
        (
            "src/features/companion/feature.json",
            include_str!("../templates/features/companion/feature.json"),
        ),
        (
            "src/features/companion/index.ts",
            include_str!("../templates/features/companion/index.ts"),
        ),
        (
            "src/features/moderation/feature.json",
            include_str!("../templates/features/moderation/feature.json"),
        ),
        (
            "src/features/moderation/index.ts",
            include_str!("../templates/features/moderation/index.ts"),
        ),
        (
            "src/features/kb/feature.json",
            include_str!("../templates/features/kb/feature.json"),
        ),
        (
            "src/features/kb/index.ts",
            include_str!("../templates/features/kb/index.ts"),
        ),
        (
            "src/features/ticket/feature.json",
            include_str!("../templates/features/ticket/feature.json"),
        ),
        (
            "src/features/ticket/index.ts",
            include_str!("../templates/features/ticket/index.ts"),
        ),
        (
            "src/features/devtools/feature.json",
            include_str!("../templates/features/devtools/feature.json"),
        ),
        (
            "src/features/devtools/index.ts",
            include_str!("../templates/features/devtools/index.ts"),
        ),
        (
            "src/features/quest/feature.json",
            include_str!("../templates/features/quest/feature.json"),
        ),
        (
            "src/features/quest/index.ts",
            include_str!("../templates/features/quest/index.ts"),
        ),
        (
            "src/features/memory/feature.json",
            include_str!("../templates/features/memory/feature.json"),
        ),
        (
            "src/features/memory/index.ts",
            include_str!("../templates/features/memory/index.ts"),
        ),
        (
            "src/features/workflow/feature.json",
            include_str!("../templates/features/workflow/feature.json"),
        ),
        (
            "src/features/workflow/index.ts",
            include_str!("../templates/features/workflow/index.ts"),
        ),
        (
            "src/features/commerce/feature.json",
            include_str!("../templates/features/commerce/feature.json"),
        ),
        (
            "src/features/commerce/index.ts",
            include_str!("../templates/features/commerce/index.ts"),
        ),
        (
            "src/features/team/feature.json",
            include_str!("../templates/features/team/feature.json"),
        ),
        (
            "src/features/team/index.ts",
            include_str!("../templates/features/team/index.ts"),
        ),
        (
            "src/features/study/feature.json",
            include_str!("../templates/features/study/feature.json"),
        ),
        (
            "src/features/study/index.ts",
            include_str!("../templates/features/study/index.ts"),
        ),
        (
            "src/features/booking/feature.json",
            include_str!("../templates/features/booking/feature.json"),
        ),
        (
            "src/features/booking/index.ts",
            include_str!("../templates/features/booking/index.ts"),
        ),
        (
            "src/features/content/feature.json",
            include_str!("../templates/features/content/feature.json"),
        ),
        (
            "src/features/content/index.ts",
            include_str!("../templates/features/content/index.ts"),
        ),
        (
            "src/features/crm/feature.json",
            include_str!("../templates/features/crm/feature.json"),
        ),
        (
            "src/features/crm/index.ts",
            include_str!("../templates/features/crm/index.ts"),
        ),
        (
            "src/features/recruiting/feature.json",
            include_str!("../templates/features/recruiting/feature.json"),
        ),
        (
            "src/features/recruiting/index.ts",
            include_str!("../templates/features/recruiting/index.ts"),
        ),
        (
            "src/features/liveops/feature.json",
            include_str!("../templates/features/liveops/feature.json"),
        ),
        (
            "src/features/liveops/index.ts",
            include_str!("../templates/features/liveops/index.ts"),
        ),
        (
            "src/features/voice/feature.json",
            include_str!("../templates/features/voice/feature.json"),
        ),
        (
            "src/features/voice/index.ts",
            include_str!("../templates/features/voice/index.ts"),
        ),
    ]
}

fn workflow_flow_skeleton() -> &'static str {
    include_str!("../templates/workflow/flow.ts")
}

const CHAT_KB_FILE: &str = "src/kb.ts";
const WORKFLOW_FLOW_FILE: &str = "src/flow.ts";
const GITIGNORE: &str = ".hbot/\nnode_modules/\n";

const TSCONFIG: &str = r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "strict": true,
    "noEmit": true,
    "types": [],
    "paths": {}
  },
  "include": ["src/**/*.ts", "hbot.d.ts"]
}
"#;

fn main_skeleton() -> &'static str {
    include_str!("../templates/main/default.ts")
}

/// 所有脚手架共用的基础命令实现；模板、preset 和 blank 项目都会写这一份。
fn basic_skeleton() -> &'static str {
    include_str!("../templates/main/basic.ts")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unique scratch directory per test, removed by [`Scratch`]'s `Drop`.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "hbot-manifest-{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_nanos())
                    .unwrap_or_default()
            ));
            fs::create_dir_all(&path).expect("建临时目录");
            Self(path)
        }

        fn write(&self, relative: &str, contents: &str) {
            let path = self.0.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("建父目录");
            }
            fs::write(path, contents).expect("写文件");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    const MINIMAL: &str = r#"{
      "name": "demo",
      "platform": { "kind": "onebot11", "ws": "ws://127.0.0.1:3001" }
    }"#;

    /// 群管白名单必须逐项解析：写错一个动作名要整份清单加载失败，而不是悄悄跳过
    /// 那一项、让用户以为“我已经声明了踢人”。
    #[test]
    fn group_capabilities_parse_and_reject_unknown_actions() {
        let scratch = Scratch::new("group-capabilities");
        scratch.write(
            MANIFEST_FILE,
            r#"{
              "name": "demo",
              "platform": { "kind": "onebot11", "ws": "ws://127.0.0.1:3001" },
              "capabilities": { "group": ["mute", "kick", "set_title"] }
            }"#,
        );
        scratch.write(ENTRY_MODULE, "export default {};\n");

        let manifest = load(&scratch.0).expect("应能加载");
        assert_eq!(
            manifest.capabilities.group,
            vec![
                hbot_core::GroupActionKind::Mute,
                hbot_core::GroupActionKind::Kick,
                hbot_core::GroupActionKind::SetTitle,
            ]
        );

        scratch.write(
            MANIFEST_FILE,
            r#"{
              "name": "demo",
              "platform": { "kind": "onebot11", "ws": "ws://127.0.0.1:3001" },
              "capabilities": { "group": ["ban_everyone"] }
            }"#,
        );
        let error = load(&scratch.0).expect_err("未知动作必须拒绝");
        assert!(
            error.to_string().contains("ban_everyone"),
            "错误信息要点名未知动作: {error}"
        );
    }

    #[test]
    fn defaults_are_applied_and_pinned_to_the_runtime_constants() {
        let scratch = Scratch::new("defaults");
        scratch.write(MANIFEST_FILE, MINIMAL);
        scratch.write(ENTRY_MODULE, "export default {};\n");

        let manifest = load(&scratch.0).expect("应能加载");
        assert_eq!(manifest.name, "demo");
        assert_eq!(manifest.entry_name(), "src/main.ts");
        assert_eq!(manifest.platform.kind, ONE_BOT_KIND);
        assert_eq!(
            manifest.platform.ws.as_deref(),
            Some("ws://127.0.0.1:3001"),
            "onebot11 的 ws 要读进来"
        );
        assert!(manifest.permissions.http.is_empty(), "默认全禁");
        assert_eq!(manifest.limits, ManifestLimits::default());

        // The manifest defaults must track `Limits::default()`, otherwise a
        // project that says nothing gets a different budget than the docs say.
        let limits = manifest.sandbox_limits();
        assert_eq!(limits, Limits::default());
        assert_eq!(limits.handler_timeout_ms(), DEFAULT_HANDLER_MS);
        assert_eq!(
            u64::try_from(limits.memory_bytes).unwrap_or(0),
            DEFAULT_HEAP_MB * 1024 * 1024
        );
        assert_eq!(MAX_HANDLER_MS, Limits::default().handler_timeout_ms());
    }

    /// 作业池上限的缺省值必须与核心常量一致：两处常量化之后，「清单不写这一项」
    /// 的行为才不会随哪一处单独调整而漂移。
    #[test]
    fn max_pending_jobs_defaults_to_the_core_ceiling_and_can_only_tighten() {
        let scratch = Scratch::new("jobs-limit");
        scratch.write(MANIFEST_FILE, MINIMAL);
        scratch.write(ENTRY_MODULE, "export default {};\n");

        let manifest = load(&scratch.0).expect("应能加载");
        assert_eq!(manifest.limits.max_pending_jobs, DEFAULT_MAX_PENDING_JOBS);
        assert_eq!(
            DEFAULT_MAX_PENDING_JOBS,
            u32::try_from(hbot_core::MAX_JOBS_PER_BOT).expect("上限应能用 u32 表示"),
            "缺省值必须等于核心的 MAX_JOBS_PER_BOT"
        );

        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h"},
                "limits":{"maxPendingJobs":3}}"#,
        );
        let tightened = load(&scratch.0).expect("调低应通过");
        assert_eq!(tightened.limits.max_pending_jobs, 3);
    }

    #[test]
    fn entry_must_be_inside_the_project_and_exist() {
        let scratch = Scratch::new("entry");
        scratch.write(ENTRY_MODULE, "export default {};\n");

        for bad in ["../out.ts", "/etc/passwd", "C:/x.ts", "src/missing.ts"] {
            scratch.write(
                MANIFEST_FILE,
                &format!(
                    r#"{{"name":"d","entry":"{bad}","platform":{{"kind":"onebot11","ws":"ws://h"}}}}"#
                ),
            );
            let error = load(&scratch.0).expect_err("应拒绝");
            assert_eq!(error.code(), "HBOT_MANIFEST_INVALID", "{bad}: {error}");
        }

        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","entry":"src/main.ts","platform":{"kind":"onebot11","ws":"ws://h"}}"#,
        );
        assert_eq!(
            load(&scratch.0).expect("相对入口应通过").entry_name(),
            "src/main.ts"
        );
    }

    #[test]
    fn unknown_fields_are_rejected_rather_than_ignored() {
        let scratch = Scratch::new("unknown");
        scratch.write(ENTRY_MODULE, "export default {};\n");
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","pltaform":{"kind":"onebot11","ws":"ws://h"},
                "platform":{"kind":"onebot11","ws":"ws://h"}}"#,
        );
        let error = load(&scratch.0).expect_err("拼错的字段必须报错");
        assert_eq!(error.code(), "HBOT_MANIFEST_INVALID");
        assert!(
            error.to_string().contains("unknown field"),
            "应指出未知字段：{error}"
        );

        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h","extra":1}}"#,
        );
        assert_eq!(
            load(&scratch.0).expect_err("嵌套未知字段也要报错").code(),
            "HBOT_MANIFEST_INVALID"
        );
    }

    #[test]
    fn syntax_errors_carry_a_json_position() {
        let scratch = Scratch::new("syntax");
        scratch.write(MANIFEST_FILE, "{\n  \"name\": \"d\",\n  bad\n}\n");

        let error = load(&scratch.0).expect_err("应报语法错");
        assert_eq!(error.code(), "HBOT_MANIFEST_INVALID");
        let position = error.position().expect("语法错要带行列");
        assert!(position.line >= 3, "位置应指向第 3 行，收到 {position}");
        assert!(error.to_string().contains("hbot.json:"), "{error}");
    }

    #[test]
    fn a_missing_manifest_has_its_own_code() {
        let scratch = Scratch::new("missing");
        let error = load(&scratch.0).expect_err("应报缺清单");
        assert_eq!(error.code(), "HBOT_MANIFEST_MISSING");
        assert!(error.to_string().contains("hbot.json"), "{error}");
    }

    /// 配额与其它三项的缺省口径**相反**：0 是合法值（= 不限），不是「漏填」。
    /// 这条测试钉的是这个反直觉的口径，别顺手把它改成 `== 0 ||` 就红。
    #[test]
    fn a_zero_quota_means_unlimited_and_is_not_refused() {
        let scratch = Scratch::new("quota-default");
        scratch.write(ENTRY_MODULE, "export default {};\n");
        scratch.write(MANIFEST_FILE, MINIMAL);

        let manifest = load(&scratch.0).expect("应能加载");
        assert_eq!(manifest.limits.quota_mb, DEFAULT_FILE_QUOTA_MB);
        assert_eq!(DEFAULT_FILE_QUOTA_MB, 0, "缺省必须是不限");
        assert_eq!(manifest.limits.file_quota_bytes(), 0);

        // 显式写 0 也要通过（用户明确写「不限」是最常见的写法）。
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h"},
                "limits":{"quotaMb":0}}"#,
        );
        assert_eq!(load(&scratch.0).expect("0 应通过").limits.quota_mb, 0);

        // 写一个具体值：字节换算是清单侧唯一的一份。
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h"},
                "limits":{"quotaMb":16}}"#,
        );
        let manifest = load(&scratch.0).expect("16 应通过");
        assert_eq!(manifest.limits.quota_mb, 16);
        assert_eq!(manifest.limits.file_quota_bytes(), 16 * 1024 * 1024);
    }
    #[test]
    fn limits_above_the_host_caps_are_refused_not_clamped() {
        let scratch = Scratch::new("caps");
        scratch.write(ENTRY_MODULE, "export default {};\n");

        for (key, value, cap) in [
            ("handlerMs", MAX_HANDLER_MS + 1, MAX_HANDLER_MS),
            ("heapMb", MAX_HEAP_MB + 1, MAX_HEAP_MB),
            ("handlerMs", 0, MAX_HANDLER_MS),
            ("heapMb", 0, MAX_HEAP_MB),
            (
                "maxPendingJobs",
                u64::from(MAX_PENDING_JOBS) + 1,
                u64::from(MAX_PENDING_JOBS),
            ),
            ("maxPendingJobs", 0, u64::from(MAX_PENDING_JOBS)),
            ("quotaMb", MAX_FILE_QUOTA_MB + 1, MAX_FILE_QUOTA_MB),
        ] {
            scratch.write(
                MANIFEST_FILE,
                &format!(
                    r#"{{"name":"d","platform":{{"kind":"onebot11","ws":"ws://h"}},
                        "limits":{{"{key}":{value}}}}}"#
                ),
            );
            let error = load(&scratch.0).expect_err("超上限必须报错");
            assert_eq!(
                error.code(),
                "HBOT_MANIFEST_INVALID",
                "{key}={value}: {error}"
            );
            assert!(error.to_string().contains(key), "报错要点名字段：{error}");
            assert!(
                error.to_string().contains(&cap.to_string()),
                "报错要给出硬上限 {cap}：{error}"
            );
        }

        // Lowering is fine and takes effect.
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h"},
                "limits":{"handlerMs":250,"heapMb":8}}"#,
        );
        let limits = load(&scratch.0).expect("调低应通过").sandbox_limits();
        assert_eq!(limits.handler_timeout_ms(), 250);
        assert_eq!(limits.memory_bytes, 8 * 1024 * 1024);
    }

    #[test]
    fn the_conversion_clamps_a_hand_built_value() {
        // Defence in depth: `load` never produces an out-of-range value, but a
        // caller can build one.
        let limits = Limits::from(ManifestLimits {
            handler_ms: u64::MAX,
            heap_mb: u64::MAX,
            max_pending_jobs: MAX_PENDING_JOBS,
            quota_mb: MAX_FILE_QUOTA_MB,
        });
        assert_eq!(limits.handler_timeout_ms(), MAX_HANDLER_MS);
        assert_eq!(
            u64::try_from(limits.memory_bytes).unwrap_or(u64::MAX),
            MAX_HEAP_MB * 1024 * 1024
        );
    }

    /// `qq_official` has no forward WS address: its gateway is discovered
    /// through the `/gateway` API. A manifest that only says the platform must
    /// therefore parse — this is the whole point of opening `kind` up.
    #[test]
    fn qq_official_parses_without_a_websocket_url() {
        let scratch = Scratch::new("qq-official");
        scratch.write(ENTRY_MODULE, "export default {};\n");
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"qq_official"}}"#,
        );

        let manifest = load(&scratch.0).expect("QQ 官方没有 ws 也必须能解析");
        assert_eq!(manifest.platform.kind, "qq_official");
        assert_eq!(manifest.platform.ws, None, "没有 ws 就是 None");

        // A hand-written draft may still carry a `ws`; it is ignored downstream,
        // not a parse/validate error. `hbot check` is what warns about it.
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"qq_official","ws":"ws://h"}}"#,
        );
        let manifest = load(&scratch.0).expect("其它平台带 ws 不报错");
        assert_eq!(manifest.platform.ws.as_deref(), Some("ws://h"));
    }

    /// The `ws` requirement is keyed on `onebot11` only, and it is a *validation*
    /// error (not a deserialization one), so the message has to name `ws`.
    #[test]
    fn onebot11_requires_a_websocket_url() {
        let scratch = Scratch::new("onebot11-no-ws");
        scratch.write(ENTRY_MODULE, "export default {};\n");

        for manifest_text in [
            r#"{"name":"d","platform":{"kind":"onebot11"}}"#,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":null}}"#,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":""}}"#,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"   "}}"#,
        ] {
            scratch.write(MANIFEST_FILE, manifest_text);
            let error = load(&scratch.0).expect_err("onebot11 缺 ws 必须拒绝");
            assert_eq!(error.code(), "HBOT_MANIFEST_INVALID", "{manifest_text}");
            assert!(
                error.to_string().contains("ws"),
                "报错要点名字段 ws：{error}"
            );
        }
    }

    #[test]
    fn onebot11_with_a_websocket_url_loads() {
        let scratch = Scratch::new("onebot11-with-ws");
        scratch.write(ENTRY_MODULE, "export default {};\n");

        for ws in ["ws://x", "wss://x"] {
            scratch.write(
                MANIFEST_FILE,
                &format!(r#"{{"name":"d","platform":{{"kind":"onebot11","ws":"{ws}"}}}}"#),
            );
            let manifest = load(&scratch.0).expect("onebot11 + ws 应通过");
            assert_eq!(manifest.platform.kind, ONE_BOT_KIND);
            assert_eq!(manifest.platform.ws.as_deref(), Some(ws));
        }
    }

    /// `kind` carries no closed value set: it is metadata for `hbot check`, not
    /// something the sandbox core validates. Unknown fields are still refused —
    /// opening the *value* must not loosen the *shape*.
    #[test]
    fn unknown_platform_kinds_are_metadata_not_errors() {
        let scratch = Scratch::new("platform");
        scratch.write(ENTRY_MODULE, "export default {};\n");

        // `telegram` is not a platform this build knows, but core must parse it.
        for manifest_text in [
            r#"{"name":"d","platform":{"kind":"telegram","ws":"ws://h"}}"#,
            r#"{"name":"d","platform":{"kind":"telegram"}}"#,
        ] {
            scratch.write(MANIFEST_FILE, manifest_text);
            let manifest = load(&scratch.0).expect("取值开放，不认识也应解析");
            assert_eq!(manifest.platform.kind, "telegram");
        }

        // The ws scheme is only checked where `ws` means something.
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"http://h"}}"#,
        );
        assert_eq!(
            load(&scratch.0).expect_err("ws 必须是 websocket").code(),
            "HBOT_MANIFEST_INVALID"
        );

        // An empty platform identifier is still nonsense, not a platform.
        for manifest_text in [
            r#"{"name":"d","platform":{"kind":""}}"#,
            r#"{"name":"d","platform":{"kind":"   "}}"#,
        ] {
            scratch.write(MANIFEST_FILE, manifest_text);
            let error = load(&scratch.0).expect_err("空 kind 要拒绝");
            assert_eq!(error.code(), "HBOT_MANIFEST_INVALID");
            assert!(error.to_string().contains("kind"), "{error}");
        }

        // Unknown *fields* inside `platform` stay refused (deny_unknown_fields).
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"qq_official","extra":1}}"#,
        );
        let error = load(&scratch.0).expect_err("未知字段仍要报错");
        assert_eq!(error.code(), "HBOT_MANIFEST_INVALID");
        assert!(error.to_string().contains("unknown field"), "{error}");

        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"  ","platform":{"kind":"onebot11","ws":"ws://h"}}"#,
        );
        assert_eq!(
            load(&scratch.0).expect_err("空名字要拒绝").code(),
            "HBOT_MANIFEST_INVALID"
        );
    }

    #[test]
    fn scaffold_writes_a_project_that_compiles() {
        let scratch = Scratch::new("scaffold");
        let report = scaffold(&scratch.0, "demo").expect("应能脚手架");

        assert_eq!(
            report.files,
            vec![
                "hbot.json".to_owned(),
                "tsconfig.json".to_owned(),
                "hbot.d.ts".to_owned(),
                "AGENTS.md".to_owned(),
                ".gitignore".to_owned(),
                "src/main.ts".to_owned(),
                "src/basic.ts".to_owned(),
            ]
        );
        assert!(
            fs::read_to_string(scratch.0.join("src/basic.ts"))
                .expect("读 src/basic.ts")
                .contains("handleBasic"),
            "blank 项目也应带基础命令实现"
        );

        // The generated manifest must load under the same rules as a hand-written
        // one...
        let manifest = load(&scratch.0).expect("骨架清单应合法");
        assert_eq!(manifest.name, "demo");
        assert_eq!(manifest.entry_name(), "src/main.ts");
        // Scaffold still starts a project on OneBot 11, with a placeholder ws.
        assert_eq!(manifest.platform.kind, ONE_BOT_KIND);
        assert!(
            manifest
                .platform
                .ws
                .as_deref()
                .is_some_and(|ws| ws.starts_with("ws://")),
            "骨架要带占位 ws，收到 {:?}",
            manifest.platform.ws
        );

        // ...the generated d.ts must be the current one...
        assert!(dts::is_host_dts_current(&scratch.0).expect("可读"));

        // ...and the generated code must actually compile, entry and all.
        let project =
            crate::compile::compile_project_with_entry(&scratch.0, &manifest.entry_name())
                .expect("骨架必须能编译");
        assert!(project.contains(ENTRY_MODULE));
        assert_eq!(project.entry(), "src/main.ts");
        assert!(
            project.module(ENTRY_MODULE).is_some_and(|module| {
                module.js.contains("defineBot") && module.js.contains("onMessage")
            }),
            "strip 后的产物应保留 defineBot 调用"
        );
    }

    #[test]
    fn scaffold_never_overwrites() {
        let scratch = Scratch::new("no-overwrite");
        fs::write(scratch.0.join("tsconfig.json"), "{}\n").expect("预置文件");

        let error = scaffold(&scratch.0, "demo").expect_err("必须拒绝");
        assert_eq!(error.code(), "HBOT_SCAFFOLD");
        assert!(error.to_string().contains("tsconfig.json"), "{error}");

        // Nothing was written before the refusal: no partial project.
        assert!(!scratch.0.join("hbot.json").exists(), "不应写半个项目");
        assert!(!scratch.0.join("src").exists(), "不应建 src");
        assert_eq!(
            fs::read_to_string(scratch.0.join("tsconfig.json")).expect("仍在"),
            "{}\n",
            "既有文件不能被改"
        );
    }

    #[test]
    fn persona_loads_and_is_validated_not_ignored() {
        let scratch = Scratch::new("persona");
        scratch.write(ENTRY_MODULE, "export default {};\n");
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"local"},
               "persona":{"name":"小退","title":"售后客服","summary":"先查订单再答复",
                 "boundaries":["不承诺退款时效"],"channels":["local"],"tags":["售后"],
                 "source":"role-after-sales"}}"#,
        );
        let manifest = load(&scratch.0).expect("人设应能加载");
        let persona = manifest.persona.expect("persona 应被读出来");
        assert_eq!(persona.name, "小退");
        assert_eq!(persona.source.as_deref(), Some("role-after-sales"));

        // 未知字段会让整个项目加载失败（与其它段同样的 deny_unknown_fields）。
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"local"},
               "persona":{"name":"小退","unknown":1}}"#,
        );
        let error = load(&scratch.0).expect_err("未知人设字段要拒绝");
        assert_eq!(error.code(), "HBOT_MANIFEST_INVALID");
        assert!(error.to_string().contains("unknown field"), "{error}");

        // 空名字 / 超长字段在 validate 阶段就被拒绝，不留到运行时。
        let empty = Persona {
            name: "  ".to_owned(),
            ..Persona::default()
        };
        assert!(validate_persona(&empty).is_err(), "空白人设名必须拒绝");
        let too_long = Persona {
            name: "名".repeat(MAX_PERSONA_NAME_CHARS + 1),
            ..Persona::default()
        };
        assert!(validate_persona(&too_long).is_err(), "超长人设名必须拒绝");
    }

    #[test]
    fn every_declared_template_scaffolds_a_loadable_and_compilable_project() {
        assert_eq!(TEMPLATE_IDS.len(), 11, "模板数量和 UI 选项必须同批改");
        for template in TEMPLATE_IDS {
            let scratch = Scratch::new(&format!("template-{template}"));
            let report = scaffold_template(&scratch.0, "demo", template)
                .unwrap_or_else(|error| panic!("模板 {template} 应能脚手架：{error}"));
            assert!(
                report.files.iter().any(|file| file == ENTRY_MODULE),
                "{template}"
            );
            assert!(
                report.files.iter().any(|file| file == "src/basic.ts"),
                "{template} 应带共用基础命令"
            );
            let main = fs::read_to_string(scratch.0.join(ENTRY_MODULE)).expect("读 src/main.ts");
            assert!(
                main.contains("handleBasic"),
                "{template} 入口应接入基础命令"
            );
            let manifest = load(&scratch.0)
                .unwrap_or_else(|error| panic!("模板 {template} 的清单必须合法：{error}"));
            assert_eq!(manifest.platform.kind, "local", "{template}");
            if template == "embedded" {
                assert!(
                    !manifest.capabilities.state.kv,
                    "embedded 模板只用 conversationId 与 reply，不应声明 state.kv"
                );
            }
            crate::compile::compile_project_with_entry(&scratch.0, &manifest.entry_name())
                .unwrap_or_else(|error| panic!("模板 {template} 的代码必须能编译：{error}"));
        }

        let scratch = Scratch::new("template-unknown");
        let error = scaffold_template(&scratch.0, "demo", "no-such").expect_err("未知模板必须拒绝");
        assert_eq!(error.code(), "HBOT_SCAFFOLD");
        assert!(error.to_string().contains("未知模板"), "{error}");
    }

    #[test]
    fn every_declared_preset_scaffolds_a_loadable_compilable_project() {
        assert_eq!(PRESET_IDS.len(), 20, "preset 数量和 UI 选项必须同批改");
        for preset_id in PRESET_IDS {
            let scratch = Scratch::new(&format!("preset-{preset_id}"));
            let report = scaffold_preset(&scratch.0, "demo", preset_id)
                .unwrap_or_else(|error| panic!("preset {preset_id} 应能脚手架：{error}"));
            assert!(
                report.files.iter().any(|file| file == ENTRY_MODULE),
                "{preset_id}"
            );
            assert!(
                report.files.iter().any(|file| file == "preset.json"),
                "{preset_id} 必须留下组合元数据"
            );
            assert!(
                report.files.iter().any(|file| file == "src/basic.ts"),
                "{preset_id} 应带共用基础命令"
            );

            let manifest = load(&scratch.0)
                .unwrap_or_else(|error| panic!("preset {preset_id} 的清单必须合法：{error}"));
            assert_eq!(manifest.platform.kind, "local", "{preset_id}");
            assert!(manifest.persona.is_some(), "{preset_id} 应带人设");
            crate::compile::compile_project_with_entry(&scratch.0, &manifest.entry_name())
                .unwrap_or_else(|error| panic!("preset {preset_id} 的代码必须能编译：{error}"));

            let registry = crate::feature::FeatureRegistry::load(scratch.0.as_path())
                .unwrap_or_else(|error| panic!("preset {preset_id} 的功能包清单必须合法：{error}"));
            assert!(
                !registry.features().is_empty(),
                "{preset_id} 至少应带一个功能包"
            );
            assert!(
                registry
                    .features()
                    .iter()
                    .any(|feature| feature.id == "basic"),
                "{preset_id} 应自动带 basic 平台基线"
            );

            let main = fs::read_to_string(scratch.0.join(ENTRY_MODULE)).expect("读 src/main.ts");
            assert!(main.contains("ROUTED"), "{preset_id} 应生成显式路由");
            assert!(main.contains("ALWAYS"), "{preset_id} 应生成 always 列表");
            // 只有把 admin 放进 always 的社群 preset 才 opt-in 群事件；客服、
            // 陪伴、直播等 preset 保持只收消息，避免旧 handler 被戳一戳刷屏。
            let expects_group_events =
                preset_id == "community-admin" || preset_id == "community-moderator";
            assert_eq!(
                main.contains("groupEvents: true"),
                expects_group_events,
                "{preset_id} 的 groupEvents opt-in 与 always 里的 admin 不一致"
            );
        }

        let scratch = Scratch::new("preset-unknown");
        let error =
            scaffold_preset(&scratch.0, "demo", "no-such").expect_err("未知 preset 必须拒绝");
        assert_eq!(error.code(), "HBOT_SCAFFOLD");
        assert!(error.to_string().contains("未知 preset"), "{error}");
    }

    #[test]
    fn chat_template_ships_faq_and_handoff() {
        let scratch = Scratch::new("chat-template-features");
        scaffold_template(&scratch.0, "demo", "chat").expect("chat 模板应能脚手架");

        let main = fs::read_to_string(scratch.0.join(ENTRY_MODULE)).expect("读 src/main.ts");
        assert!(main.contains("findFaq"), "chat 模板应接入本地 FAQ");
        assert!(main.contains("requestHuman"), "chat 模板应带转人工路径");
        assert!(main.contains("ctx.notify"), "转人工应通知管理员");
        assert!(main.contains("handoff:"), "chat 模板应持久化人工状态");
        assert!(
            !main.contains("groupEvents"),
            "chat 模板没有群管包，不能默认接收群事件，否则每条戳一戳都会进客服 handler"
        );

        let manifest = fs::read_to_string(scratch.0.join(MANIFEST_FILE)).expect("读 hbot.json");
        assert!(
            manifest.contains("REPLACE_WITH_ADMIN_CONVERSATION_ID"),
            "chat 模板应把管理员通知目标留成显式占位符"
        );

        let kb = fs::read_to_string(scratch.0.join(CHAT_KB_FILE)).expect("读 src/kb.ts");
        assert_eq!(
            kb.matches("question: '").count(),
            20,
            "示例 FAQ 应保持 20 条，方便替换和验收"
        );
    }

    #[test]
    fn community_template_ships_feature_packages_silence_and_checkin() {
        let scratch = Scratch::new("community-template-features");
        scaffold_template(&scratch.0, "demo", "community").expect("community 模板应能脚手架");

        let main = fs::read_to_string(scratch.0.join(ENTRY_MODULE)).expect("读 src/main.ts");
        assert!(
            main.contains("ALWAYS"),
            "community 模板应把无命令功能包与路由功能包分开"
        );
        assert!(
            main.contains("ctx.command"),
            "community 模板应消费宿主路由出来的 ctx.command"
        );
        assert!(
            main.contains("ctx.feature.enabled"),
            "community 模板应检查本会话开关"
        );
        assert!(main.contains("默认沉默"), "community 模板应默认沉默");

        let manifest = fs::read_to_string(scratch.0.join(MANIFEST_FILE)).expect("读 hbot.json");
        assert!(
            manifest.contains("\"history\": true"),
            "community 模板应声明 state.history，chatcount 才能读最近 50 条"
        );

        let registry =
            crate::feature::FeatureRegistry::load(scratch.0.as_path()).expect("功能包清单应合法");
        let ids: Vec<_> = registry
            .features()
            .iter()
            .map(|feature| feature.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "ahsai",
                "aiimage",
                "airecord",
                "alipayvoice",
                "animetrace",
                "b14",
                "baiduaudit",
                "base64gua",
                "baseamasiro",
                "bilibili",
                "bilibiliparse",
                "bilibilipush",
                "bilicover",
                "book_review",
                "breakrepeat",
                "chatcount",
                "checkin",
                "chouxianghua",
                "chrev",
                "cpstory",
                "crypter",
                "danbooru",
                "dice",
                "dish",
                "draw",
                "drawlots",
                "drift_bottle",
                "emojimix",
                "emozi",
                "event",
                "font",
                "fortune",
                "gif",
                "github",
                "guard",
                "guess",
                "guessmusic",
                "handou",
                "hitokoto",
                "hs",
                "hyaku",
                "jandan",
                "joke",
                "jptingroom",
                "keyword",
                "kfccrazythursday",
                "kokomi",
                "mcfish",
                "midicreate",
                "minecraftobserver",
                "movies",
                "music",
                "nbnhhsh",
                "nihongo",
                "novel",
                "omikuji",
                "pick",
                "pig",
                "poker",
                "poll",
                "quote",
                "qzone",
                "rank",
                "realcugan",
                "reborn",
                "rss",
                "rules",
                "saucenao",
                "shindan",
                "sleep_manage",
                "steam",
                "system",
                "tarot",
                "thesaurus",
                "tiangou",
                "tracemoe",
                "translate",
                "vtb_quotation",
                "wallet",
                "wantquotes",
                "warframeapi",
                "weather",
                "word_count",
                "wordle",
                "wtf",
                "ygocdb",
                "ygotrade",
                "ymgal"
            ]
        );

        let checkin = fs::read_to_string(scratch.0.join("src/features/checkin/index.ts"))
            .expect("读签到功能包");
        assert!(checkin.contains("pointsPerDay"), "签到应支持会话配置");
        assert!(checkin.contains("points:"), "签到应保留积分键");

        let guard =
            fs::read_to_string(scratch.0.join("src/features/guard/index.ts")).expect("读风控包");
        assert!(guard.contains("RISK_WORDS"), "风控包应带风控词表");
        assert!(
            guard.contains("不会") || guard.contains("不自动"),
            "风控包必须写清不自动踢人/禁言"
        );

        let keyword = fs::read_to_string(scratch.0.join("src/features/keyword/index.ts"))
            .expect("读关键词包");
        assert!(keyword.contains("replies"), "关键词包应读会话配置");
        let dice =
            fs::read_to_string(scratch.0.join("src/features/dice/index.ts")).expect("读掷骰包");
        assert!(dice.contains("MAX_DICE"), "掷骰包应限制骰子数量");
        let rank =
            fs::read_to_string(scratch.0.join("src/features/rank/index.ts")).expect("读排行包");
        assert!(rank.contains("points:"), "排行包应复用签到积分键");
        let translate = fs::read_to_string(scratch.0.join("src/features/translate/index.ts"))
            .expect("读翻译包");
        assert!(
            translate.contains("ctx.ai.complete"),
            "翻译包应走宿主 AI 面"
        );
        let poll =
            fs::read_to_string(scratch.0.join("src/features/poll/index.ts")).expect("读投票包");
        assert!(poll.contains("poll:"), "投票包应写会话级状态");
        let pick =
            fs::read_to_string(scratch.0.join("src/features/pick/index.ts")).expect("读选择包");
        assert!(pick.contains("MAX_OPTIONS"), "选择包应限制选项数量");
        let quote =
            fs::read_to_string(scratch.0.join("src/features/quote/index.ts")).expect("读语录包");
        assert!(quote.contains("DEFAULT_QUOTES"), "语录包应带默认示例");
        let guess =
            fs::read_to_string(scratch.0.join("src/features/guess/index.ts")).expect("读猜数字包");
        assert!(guess.contains("MAX_TRIES"), "猜数字包应限制次数");
        let fortune =
            fs::read_to_string(scratch.0.join("src/features/fortune/index.ts")).expect("读运势包");
        assert!(fortune.contains("FORTUNES"), "运势包应带示例文案");
        let weather =
            fs::read_to_string(scratch.0.join("src/features/weather/index.ts")).expect("读天气包");
        assert!(
            weather.contains("ctx.http.get") && weather.contains("wttr.in"),
            "天气包应演示宿主 HTTP 面"
        );
        let music =
            fs::read_to_string(scratch.0.join("src/features/music/index.ts")).expect("读点歌包");
        assert!(
            music.contains("music.163.com") && music.contains("ctx.http.get"),
            "点歌包应演示外部检索 API"
        );
        let rss =
            fs::read_to_string(scratch.0.join("src/features/rss/index.ts")).expect("读订阅包");
        assert!(
            rss.contains("itemsOf") && rss.contains("ctx.http.get"),
            "订阅包应演示 RSS/Atom 读取"
        );

        let agents = fs::read_to_string(scratch.0.join("AGENTS.md")).expect("读 AGENTS.md");
        assert_eq!(
            agents.matches("默认沉默").count(),
            1,
            "community 的 AGENTS 说明必须写清默认沉默"
        );
        assert!(
            agents.contains("ctx.group.perform"),
            "community 的 AGENTS 应指向显式群管调用"
        );
    }

    #[test]
    fn workflow_template_ships_slots_confirm_and_request_audit() {
        let scratch = Scratch::new("workflow-template-features");
        scaffold_template(&scratch.0, "demo", "workflow").expect("workflow 模板应能脚手架");

        let main = fs::read_to_string(scratch.0.join(ENTRY_MODULE)).expect("读 src/main.ts");
        assert!(main.contains("submitFlow"), "workflow 模板应带提交动作");
        assert!(main.contains("request:"), "提交应保留完整审计记录");
        assert!(main.contains("ticket:"), "提交应进人工工单面板");
        assert!(main.contains("undoLast"), "workflow 模板应支持撤销");

        let flow = fs::read_to_string(scratch.0.join(WORKFLOW_FLOW_FILE)).expect("读 src/flow.ts");
        assert!(flow.contains("KIND_OPTIONS"), "槽位应带办理类型分支");
        assert!(flow.contains("isValidContact"), "槽位应校验联系方式");

        let agents = fs::read_to_string(scratch.0.join("AGENTS.md")).expect("读 AGENTS.md");
        assert!(
            agents.contains("request:<id>"),
            "workflow 的 AGENTS 说明必须写清审计记录"
        );
    }

    #[test]
    fn game_template_ships_rounds_stats_and_atomic_settlement() {
        let scratch = Scratch::new("game-template-features");
        scaffold_template(&scratch.0, "demo", "game").expect("game 模板应能脚手架");

        let main = fs::read_to_string(scratch.0.join(ENTRY_MODULE)).expect("读 src/main.ts");
        assert!(main.contains("parseGuess"), "game 模板应解析猜测数字");
        assert!(main.contains("scoreFor"), "game 模板应带按次数计分");
        assert!(main.contains("setMany"), "对局结算应一次写对局与战绩");
        assert!(main.contains("stats:"), "game 模板应保留累计战绩");
        assert!(main.contains("/战绩"), "game 模板应能查战绩");

        let agents = fs::read_to_string(scratch.0.join("AGENTS.md")).expect("读 AGENTS.md");
        assert!(
            agents.contains("文本猜数字"),
            "game 的 AGENTS 说明必须写清边界"
        );
        assert!(agents.contains("game:<conversationId>"), "应写清对局键");
    }

    #[test]
    fn declared_job_types_carry_their_budget_and_retries() {
        let scratch = Scratch::new("jobs-declared");
        scratch.write(ENTRY_MODULE, "export default {};\n");
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h"},
               "capabilities":{"jobs":[
                 {"name":"settle-war","budgetMs":120000,"retries":2},
                 {"name":"fan-out"}
               ]}}"#,
        );

        let manifest = load(&scratch.0).expect("应能加载");
        let jobs = manifest.capabilities.jobs();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].name, "settle-war");
        assert_eq!(jobs[0].budget_ms, 120_000);
        assert_eq!(jobs[0].retries, 2);
        // 省略的字段走契约缺省值，不是 0 预算；否则每种作业都得把 60000 抄一遍。
        assert_eq!(jobs[1].budget_ms, hbot_core::DEFAULT_JOB_BUDGET_MS);
        assert_eq!(jobs[1].retries, hbot_core::DEFAULT_JOB_RETRIES);
    }

    #[test]
    fn a_job_type_table_that_breaks_the_contract_fails_the_load() {
        let scratch = Scratch::new("jobs-invalid");
        scratch.write(ENTRY_MODULE, "export default {};\n");

        // 预算超上限：加载就报，不等到第一次入队。
        let too_long = format!(
            r#"{{"name":"d","platform":{{"kind":"onebot11","ws":"ws://h"}},
               "capabilities":{{"jobs":[{{"name":"settle-war","budgetMs":{}}}]}}}}"#,
            hbot_core::MAX_JOB_BUDGET_MS + 1
        );
        scratch.write(MANIFEST_FILE, &too_long);
        let error = load(&scratch.0).expect_err("超上限预算必须拒绝");
        assert_eq!(error.code(), "HBOT_MANIFEST_INVALID", "{error}");
        assert!(error.to_string().contains("capabilities.jobs"), "{error}");

        // 重名。
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h"},
               "capabilities":{"jobs":[{"name":"a"},{"name":"a"}]}}"#,
        );
        let error = load(&scratch.0).expect_err("重名必须拒绝");
        assert!(error.to_string().contains("重复声明"), "{error}");

        // 名字为空。
        scratch.write(
            MANIFEST_FILE,
            r#"{"name":"d","platform":{"kind":"onebot11","ws":"ws://h"},
               "capabilities":{"jobs":[{"name":"  "}]}}"#,
        );
        let error = load(&scratch.0).expect_err("空名字必须拒绝");
        assert!(error.to_string().contains("作业名"), "{error}");
    }
}
