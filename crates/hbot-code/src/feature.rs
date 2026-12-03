//! 项目级功能包（feature packages）。
//!
//! 功能包是**项目里的 TypeScript**，不是宿主插件运行时：一个包住在
//! `src/features/<id>/`，用 `feature.json` 声明元数据，用 `index.ts` 写玩法。
//! 宿主只负责三件事：
//!
//! * 扫描并校验清单（本模块）——非法清单是编译错误，不静默跳过；
//! * 把「本会话是否启用 / 配置是什么」放进每次消息事件（`hbot-rpc`）；
//! * 通过 `ctx.feature` 把这份快照暴露给生成代码（`runtime/feature_api.rs`）。
//!
//! 宿主还负责两件横切面：**命令路由**（按清单里的 `commands` 把消息分给唯一
//! 一个功能包）与**每功能限流**（清单里的 `rateLimit`）。玩法代码不需要自己
//! 解析 `ctx.text` 的首词，也不需要在每条消息里手写冷却。
//!
//! 平台能力白名单仍由 `hbot.json` 的 `capabilities` 统一授权，功能包只声明
//! 自己“用到了什么”，不构成授权。

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::CodeError;

/// 功能包目录，相对项目根。
pub const FEATURES_DIR: &str = "src/features";

/// 每个功能包的清单文件名。
pub const FEATURE_FILE: &str = "feature.json";

/// 一个项目最多允许的功能包数量。
///
/// 社区模板已经覆盖 ZeroBot-Plugin 的全部群聊玩法清单（88 个），上限必须高于
/// 这个数；取 128 留出用户自己加包的空间，同时仍然挡住“把整个插件市场塞进一个
/// 项目”的失控情况。
pub const MAX_FEATURES: usize = 128;

/// 功能包 id 的最大字节数。
pub const MAX_FEATURE_ID_BYTES: usize = 64;

/// 展示名的最大字符数。
pub const MAX_FEATURE_NAME_CHARS: usize = 64;

/// 描述的最大字符数。
pub const MAX_FEATURE_DESCRIPTION_CHARS: usize = 280;

/// 一个功能包最多声明多少条命令。
pub const MAX_FEATURE_COMMANDS: usize = 32;

/// 单条命令的最大字符数。
pub const MAX_COMMAND_CHARS: usize = 32;

/// 一个功能包最多声明多少项能力。
pub const MAX_FEATURE_CAPABILITIES: usize = 16;

/// 单项能力的最大字符数。
pub const MAX_CAPABILITY_CHARS: usize = 64;

/// 单条命令每分钟最多触发多少次（`rateLimit.perMinute` 的上限）。
///
/// 取 6000：再高的“每分钟”已经不是限流，而是把宿主当成计步器；需要更高吞吐的
/// 场景应该在 `hbot.json` 的 `limits` 上调预算，而不是绕过限流。
pub const MAX_RATE_PER_MINUTE: u32 = 6_000;

/// 单用户每分钟最多触发多少次（`rateLimit.perUserPerMinute` 的上限）。
pub const MAX_RATE_PER_USER_PER_MINUTE: u32 = 600;

/// 限流窗口（固定一分钟）。
pub const RATE_WINDOW_MS: i64 = 60_000;

/// 未知功能包 id 的稳定错误码（JS 侧看到的消息前缀）。
pub const UNKNOWN_CODE: &str = "HBOT_FEATURE_UNKNOWN";

/// `feature.json` 的内容。
///
/// 字段用 camelCase，与项目里其它 JSON（`hbot.json`）保持一致。未知字段直接
/// 拒绝：拼错的 `defaultEnable` 如果被忽略，功能会以默认值启用/停用，问题很难查。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeatureManifest {
    /// 功能包 id；必须与目录名一致，`[a-z0-9_-]`，字母或数字开头。
    pub id: String,
    /// 展示名；缺省用 id。
    #[serde(default)]
    pub name: String,
    /// 一句话说明；缺省为空串。
    #[serde(default)]
    pub description: String,
    /// 新会话默认是否启用；缺省 `true`。
    #[serde(default = "default_enabled")]
    pub default_enabled: bool,
    /// 这个包接管的命令名（供 UI/文档展示；P0 不做宿主路由）。
    #[serde(default)]
    pub commands: Vec<String>,
    /// 这个包用到的宿主能力（如 `state.kv`、`group.mute`；供 UI/文档展示）。
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// 宿主级限流；缺省全 0 = 不限。
    #[serde(default)]
    pub rate_limit: FeatureRateLimit,
}

/// 一个功能包的命令限流配置（固定一分钟窗口）。
///
/// `perMinute` 统计整个会话；`perUserPerMinute` 按发送者再算一层。两个都为 0
/// 表示不限。功能包自己仍可以做更细的业务冷却（例如签到一天一次），宿主限流
/// 只负责“别让一个功能被刷爆”。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeatureRateLimit {
    /// 每会话每分钟最多触发次数；0 = 不限。
    #[serde(default)]
    pub per_minute: u32,
    /// 每会话每用户每分钟最多触发次数；0 = 不限。
    #[serde(default)]
    pub per_user_per_minute: u32,
}

impl FeatureRateLimit {
    /// 是否完全没有限流。
    #[must_use]
    pub const fn is_unlimited(&self) -> bool {
        self.per_minute == 0 && self.per_user_per_minute == 0
    }
}

/// 宿主按 `commands` 路由出来的命令。
///
/// 只包含**本会话已启用**的功能包；命令名大小写敏感（中文命令没有大小写），
/// 首词允许带一个 `/` 前缀（`commands: ["签到"]` 同时匹配 `签到` 与 `/签到`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureCommand {
    /// 命中的功能包 id。
    pub feature_id: String,
    /// 清单里声明的命令名（不是用户输入的首词）。
    pub name: String,
    /// 首词之后的参数（已修剪两端空白）。
    pub args: String,
    /// 用户原始文本（已修剪两端空白，可能仍带 `@机器人` 前缀）。
    pub raw: String,
}

/// 把一条消息的首词路由到一个已启用的功能包。
///
/// 规则：
/// * 去掉开头的 `@xxx`（平台常把机器人 mention 留在文本里）；
/// * 取第一个空白分隔的词，允许一个前导 `/`；
/// * 只在 `enabled == true` 的清单里找，完全匹配才算命中；
/// * 多个功能包声明同一命令是编译期错误，所以这里最多命中一个。
#[must_use]
pub fn route_command(text: &str, states: &[FeatureState]) -> Option<FeatureCommand> {
    let raw = text.trim();
    if raw.is_empty() {
        return None;
    }
    let without_mention = raw
        .strip_prefix('@')
        .and_then(|rest| rest.split_once(char::is_whitespace))
        .map_or(raw, |(_, rest)| rest.trim_start());
    if without_mention.is_empty() {
        return None;
    }
    let (token, args) = without_mention
        .split_once(char::is_whitespace)
        .map_or((without_mention, ""), |(token, args)| (token, args.trim()));
    let name = token.strip_prefix('/').unwrap_or(token);
    if name.is_empty() {
        return None;
    }
    states
        .iter()
        .filter(|state| state.enabled)
        .find(|state| state.commands.iter().any(|command| command == name))
        .map(|state| FeatureCommand {
            feature_id: state.id.clone(),
            name: name.to_owned(),
            args: args.to_owned(),
            raw: raw.to_owned(),
        })
}

/// 每功能限流器（进程内，按 bot 实例持有）。
///
/// 只保存“最近一分钟内每次触发的时间戳”。窗口是**滑动**的：过期的条目在每次
/// 检查时从队头清掉，所以内存上界是「窗口内实际触发次数」，不是历史总量。
#[derive(Debug, Default)]
pub struct FeatureRateLimiter {
    windows: Mutex<HashMap<RateKey, VecDeque<i64>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RateKey {
    feature_id: String,
    conversation_id: String,
    sender_id: String,
}

/// 一次限流检查的结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateDecision {
    /// 放行；调用方随后应记账（`record`）。
    Allow,
    /// 超限；调用方应直接回一条提示，不进入功能包。
    Limited,
}

impl FeatureRateLimiter {
    /// 检查并记账：放行时把 `now_ms` 记进窗口。
    ///
    /// 检查与记账在同一个锁里完成，避免并发消息同时看到“还差一个名额”。
    /// `limits.is_unlimited()` 时完全不建桶。
    pub fn check(
        &self,
        feature_id: &str,
        conversation_id: &str,
        sender_id: &str,
        limits: FeatureRateLimit,
        now_ms: i64,
    ) -> RateDecision {
        if limits.is_unlimited() {
            return RateDecision::Allow;
        }
        let total_key = RateKey {
            feature_id: feature_id.to_owned(),
            conversation_id: conversation_id.to_owned(),
            sender_id: String::new(),
        };
        let user_key = RateKey {
            feature_id: feature_id.to_owned(),
            conversation_id: conversation_id.to_owned(),
            sender_id: sender_id.to_owned(),
        };
        let mut windows = lock(&self.windows);
        let total = prune(windows.entry(total_key.clone()).or_default(), now_ms).len();
        let per_user = prune(windows.entry(user_key.clone()).or_default(), now_ms).len();
        let limited = (limits.per_minute > 0 && total >= limits.per_minute as usize)
            || (limits.per_user_per_minute > 0 && per_user >= limits.per_user_per_minute as usize);
        if limited {
            return RateDecision::Limited;
        }
        if limits.per_minute > 0 {
            windows
                .get_mut(&total_key)
                .expect("total bucket was just created")
                .push_back(now_ms);
        }
        if limits.per_user_per_minute > 0 {
            windows
                .get_mut(&user_key)
                .expect("user bucket was just created")
                .push_back(now_ms);
        }
        RateDecision::Allow
    }

    /// 当前窗口里某个用户键的触发次数（测试/诊断用）。
    #[must_use]
    pub fn len(&self, feature_id: &str, conversation_id: &str, sender_id: &str) -> usize {
        lock(&self.windows)
            .get(&RateKey {
                feature_id: feature_id.to_owned(),
                conversation_id: conversation_id.to_owned(),
                sender_id: sender_id.to_owned(),
            })
            .map_or(0, VecDeque::len)
    }
}

fn prune(window: &mut VecDeque<i64>, now_ms: i64) -> &mut VecDeque<i64> {
    while window
        .front()
        .is_some_and(|at| now_ms - at >= RATE_WINDOW_MS)
    {
        window.pop_front();
    }
    window
}

/// 当前 Unix 毫秒（宿主在生产里传 `Clock`；这个函数只给测试和模板兜底）。
#[must_use]
pub fn now_unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn default_enabled() -> bool {
    true
}

impl FeatureManifest {
    /// 把清单和一次会话的有效状态合成为事件里的快照。
    #[must_use]
    pub fn state(&self, enabled: bool, config: serde_json::Value) -> FeatureState {
        FeatureState {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            default_enabled: self.default_enabled,
            commands: self.commands.clone(),
            capabilities: self.capabilities.clone(),
            enabled,
            config,
        }
    }
}

/// 一条消息事件携带的功能包快照。
///
/// 快照是**每事件**的，不是 isolate 启动时的：用户在 UI 里关掉一个功能，下一条
/// 消息就该看到 `enabled: false`，不需要重启 bot。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureState {
    /// 功能包 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 说明。
    pub description: String,
    /// 清单里的默认值（UI 用来显示「已改过」）。
    pub default_enabled: bool,
    /// 声明的命令名。
    pub commands: Vec<String>,
    /// 声明的能力。
    pub capabilities: Vec<String>,
    /// 本会话的实际开关。
    pub enabled: bool,
    /// 本会话的配置（JSON 对象）。
    pub config: serde_json::Value,
}

/// 一个 isolate 当前事件看到的功能包快照。
///
/// 每事件替换一次：事件 JSON 的 `features` 字段由宿主拼好，`build_event` 把它灌进
/// 这里；`ctx.feature.*` 只读这个槽。isolate 跨事件复用，所以**每次都必须覆盖或
/// 清空**，否则下一条消息会读到上一条的功能开关。
#[derive(Debug, Default)]
pub struct FeatureSlot {
    states: Mutex<Vec<FeatureState>>,
}

impl FeatureSlot {
    /// 空快照：没有功能包，或这个事件没有功能上下文。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 替换本事件的快照。
    pub fn set(&self, states: Vec<FeatureState>) {
        *lock(&self.states) = states;
    }

    /// 清空快照（非消息事件用，避免继承上一条消息的功能开关）。
    pub fn reset(&self) {
        lock(&self.states).clear();
    }

    /// 本事件的功能包列表。
    #[must_use]
    pub fn states(&self) -> Vec<FeatureState> {
        lock(&self.states).clone()
    }

    /// 按 id 查一个功能包。
    #[must_use]
    pub fn get(&self, id: &str) -> Option<FeatureState> {
        lock(&self.states)
            .iter()
            .find(|state| state.id == id)
            .cloned()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 一个项目里全部功能包的清单集合。
#[derive(Clone, Debug, Default)]
pub struct FeatureRegistry {
    features: Vec<FeatureManifest>,
}

impl FeatureRegistry {
    /// 扫描 `root/src/features/*/feature.json` 并按目录名排序。
    ///
    /// `src/features` 不存在 = 这个项目没有功能包，返回空集合。目录存在但某个
    /// 子目录缺清单、清单非法、id 与目录名不一致，都返回
    /// [`CodeError::FeatureInvalid`]；不做「跳过坏文件继续跑」——那会让用户以为
    /// 功能包已经加载了。
    ///
    /// # Errors
    ///
    /// 目录读取失败是 [`CodeError::Io`]；清单缺失/非法是
    /// [`CodeError::FeatureInvalid`]。
    pub fn load(root: &Path) -> Result<Self, CodeError> {
        let paths = Self::manifest_paths(root)?;
        if paths.len() > MAX_FEATURES {
            return Err(CodeError::FeatureInvalid {
                path: FEATURES_DIR.to_owned(),
                message: format!(
                    "功能包数量 {} 超过上限 {MAX_FEATURES}；一个项目不要塞这么多玩法",
                    paths.len()
                ),
            });
        }
        let mut features = Vec::with_capacity(paths.len());
        for path in paths {
            features.push(load_manifest(root, &path)?);
        }
        let mut owners: HashMap<String, String> = HashMap::new();
        for feature in &features {
            for command in &feature.commands {
                if let Some(owner) = owners.insert(command.clone(), feature.id.clone()) {
                    return Err(CodeError::FeatureInvalid {
                        path: format!("{FEATURES_DIR}/{}/{FEATURE_FILE}", feature.id),
                        message: format!(
                            "命令 `{command}` 同时被 `{owner}` 与 `{}` 声明；命令必须全项目唯一，否则宿主无法路由",
                            feature.id
                        ),
                    });
                }
            }
        }
        Ok(Self { features })
    }

    /// 功能包清单文件的绝对路径（按项目相对路径排序）。
    ///
    /// 指纹缓存也用它：改 `feature.json` 必须触发一次重新编译，否则新清单要等到
    /// 下一次源码改动才生效。
    ///
    /// # Errors
    ///
    /// 目录读取失败时返回 [`CodeError::Io`]。
    pub fn manifest_paths(root: &Path) -> Result<Vec<PathBuf>, CodeError> {
        let directory = root.join(FEATURES_DIR);
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(CodeError::Io {
                    path: directory,
                    source,
                });
            }
        };
        let mut paths = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| CodeError::Io {
                path: directory.clone(),
                source,
            })?;
            let file_type = entry.file_type().map_err(|source| CodeError::Io {
                path: entry.path(),
                source,
            })?;
            if !file_type.is_dir() {
                continue;
            }
            let path = entry.path().join(FEATURE_FILE);
            if !path.is_file() {
                return Err(CodeError::FeatureInvalid {
                    path: relative(root, &entry.path()),
                    message: format!(
                        "功能包目录里没有 {FEATURE_FILE}；每个功能包都必须有清单，不能只放代码"
                    ),
                });
            }
            paths.push(path);
        }
        paths.sort();
        Ok(paths)
    }

    /// 全部清单，按 id 升序。
    #[must_use]
    pub fn features(&self) -> &[FeatureManifest] {
        &self.features
    }

    /// 按 id 查一个清单。
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&FeatureManifest> {
        self.features.iter().find(|feature| feature.id == id)
    }

    /// 是否没有功能包。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.features.is_empty()
    }

    /// 功能包数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.features.len()
    }
}

fn load_manifest(root: &Path, path: &Path) -> Result<FeatureManifest, CodeError> {
    let text = std::fs::read_to_string(path).map_err(|source| CodeError::Io {
        path: path.to_owned(),
        source,
    })?;
    let mut manifest: FeatureManifest =
        serde_json::from_str(&text).map_err(|error| CodeError::FeatureInvalid {
            path: relative(root, path),
            message: error.to_string(),
        })?;

    let directory_id = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    if manifest.id != directory_id {
        return Err(CodeError::FeatureInvalid {
            path: relative(root, path),
            message: format!(
                "id `{}` 与目录名 `{directory_id}` 不一致；功能包 id 必须等于目录名，否则 UI 和开关会对不上",
                manifest.id
            ),
        });
    }
    validate_id(&manifest.id).map_err(|message| CodeError::FeatureInvalid {
        path: relative(root, path),
        message,
    })?;

    if manifest.name.trim().is_empty() {
        manifest.name = manifest.id.clone();
    }
    if manifest.name.chars().count() > MAX_FEATURE_NAME_CHARS {
        return Err(CodeError::FeatureInvalid {
            path: relative(root, path),
            message: format!("name 超过 {MAX_FEATURE_NAME_CHARS} 个字符"),
        });
    }
    if manifest.description.chars().count() > MAX_FEATURE_DESCRIPTION_CHARS {
        return Err(CodeError::FeatureInvalid {
            path: relative(root, path),
            message: format!("description 超过 {MAX_FEATURE_DESCRIPTION_CHARS} 个字符"),
        });
    }
    if manifest.commands.len() > MAX_FEATURE_COMMANDS {
        return Err(CodeError::FeatureInvalid {
            path: relative(root, path),
            message: format!("commands 超过 {MAX_FEATURE_COMMANDS} 条"),
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    for command in &manifest.commands {
        if command.is_empty() || command.chars().count() > MAX_COMMAND_CHARS {
            return Err(CodeError::FeatureInvalid {
                path: relative(root, path),
                message: format!("命令 `{command}` 为空或超过 {MAX_COMMAND_CHARS} 个字符"),
            });
        }
        if command.chars().any(char::is_whitespace) {
            return Err(CodeError::FeatureInvalid {
                path: relative(root, path),
                message: format!("命令 `{command}` 不能包含空白字符"),
            });
        }
        if !seen.insert(command.as_str()) {
            return Err(CodeError::FeatureInvalid {
                path: relative(root, path),
                message: format!("命令 `{command}` 重复声明"),
            });
        }
    }
    if manifest.capabilities.len() > MAX_FEATURE_CAPABILITIES {
        return Err(CodeError::FeatureInvalid {
            path: relative(root, path),
            message: format!("capabilities 超过 {MAX_FEATURE_CAPABILITIES} 项"),
        });
    }
    for capability in &manifest.capabilities {
        if !valid_capability(capability) {
            return Err(CodeError::FeatureInvalid {
                path: relative(root, path),
                message: format!(
                    "能力 `{capability}` 非法；只允许小写字母、数字、`_`、`-`，用 `.` 分段，最长 {MAX_CAPABILITY_CHARS} 个字符"
                ),
            });
        }
    }
    if manifest.rate_limit.per_minute > MAX_RATE_PER_MINUTE {
        return Err(CodeError::FeatureInvalid {
            path: relative(root, path),
            message: format!(
                "rateLimit.perMinute 超过 {MAX_RATE_PER_MINUTE}；需要更高吞吐请调 hbot.json 的 limits"
            ),
        });
    }
    if manifest.rate_limit.per_user_per_minute > MAX_RATE_PER_USER_PER_MINUTE {
        return Err(CodeError::FeatureInvalid {
            path: relative(root, path),
            message: format!("rateLimit.perUserPerMinute 超过 {MAX_RATE_PER_USER_PER_MINUTE}"),
        });
    }
    Ok(manifest)
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_FEATURE_ID_BYTES {
        return Err(format!("id 必须为 1–{MAX_FEATURE_ID_BYTES} 字节"));
    }
    if !id
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
    {
        return Err("id 必须以字母或数字开头".to_owned());
    }
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err("id 只允许字母、数字、`_`、`-`".to_owned());
    }
    Ok(())
}

fn valid_capability(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_CAPABILITY_CHARS
        && value.split('.').all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || byte == b'_'
                        || byte == b'-'
                })
        })
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempProject(std::path::PathBuf);

    impl TempProject {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "hbot-feature-{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_nanos())
                    .unwrap_or(0)
            ));
            std::fs::create_dir_all(&path).expect("create project dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempProject {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn project(label: &str) -> TempProject {
        TempProject::new(label)
    }

    fn write(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create dir");
        }
        std::fs::write(path, content).expect("write file");
    }

    #[test]
    fn missing_features_directory_is_empty() {
        let dir = project("feature-empty");
        let registry = FeatureRegistry::load(dir.path()).expect("load");
        assert!(registry.is_empty());
        assert_eq!(registry.len(), 0);
    }

    #[test]
    fn loads_sorted_manifests_and_defaults() {
        let dir = project("feature-sorted");
        write(
            dir.path(),
            "src/features/signin/feature.json",
            r#"{ "id": "signin", "name": "签到", "commands": ["签到"], "capabilities": ["state.kv"] }"#,
        );
        write(
            dir.path(),
            "src/features/duel/feature.json",
            r#"{ "id": "duel", "defaultEnabled": false }"#,
        );
        let registry = FeatureRegistry::load(dir.path()).expect("load");
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.features()[0].id, "duel");
        assert_eq!(registry.features()[0].name, "duel");
        assert!(!registry.features()[0].default_enabled);
        assert_eq!(registry.features()[1].id, "signin");
        assert!(registry.features()[1].default_enabled);
        assert_eq!(registry.features()[1].commands, ["签到"]);
        assert_eq!(registry.features()[1].capabilities, ["state.kv"]);
    }

    #[test]
    fn id_must_match_directory() {
        let dir = project("feature-id-mismatch");
        write(
            dir.path(),
            "src/features/signin/feature.json",
            r#"{ "id": "checkin" }"#,
        );
        let error = FeatureRegistry::load(dir.path()).expect_err("must reject");
        assert!(matches!(error, CodeError::FeatureInvalid { .. }));
        assert!(error.to_string().contains("目录名"));
    }

    #[test]
    fn missing_manifest_is_an_error() {
        let dir = project("feature-missing");
        std::fs::create_dir_all(dir.path().join("src/features/signin")).expect("create dir");
        write(
            dir.path(),
            "src/features/signin/index.ts",
            "export const x = 1;",
        );
        let error = FeatureRegistry::load(dir.path()).expect_err("must reject");
        assert!(error.to_string().contains(FEATURE_FILE));
    }

    #[test]
    fn duplicate_commands_are_rejected() {
        let dir = project("feature-duplicate-command");
        write(
            dir.path(),
            "src/features/signin/feature.json",
            r#"{ "id": "signin", "commands": ["签到", "签到"] }"#,
        );
        let error = FeatureRegistry::load(dir.path()).expect_err("must reject");
        assert!(error.to_string().contains("重复"));
    }

    #[test]
    fn unknown_field_is_rejected() {
        let dir = project("feature-unknown-field");
        write(
            dir.path(),
            "src/features/signin/feature.json",
            r#"{ "id": "signin", "defaultEnable": false }"#,
        );
        let error = FeatureRegistry::load(dir.path()).expect_err("must reject");
        assert!(matches!(error, CodeError::FeatureInvalid { .. }));
    }

    #[test]
    fn duplicate_command_across_features_is_rejected() {
        let dir = project("feature-duplicate-cross");
        write(
            dir.path(),
            "src/features/checkin/feature.json",
            r#"{ "id": "checkin", "commands": ["签到"] }"#,
        );
        write(
            dir.path(),
            "src/features/other/feature.json",
            r#"{ "id": "other", "commands": ["签到"] }"#,
        );
        let error = FeatureRegistry::load(dir.path()).expect_err("must reject");
        assert!(error.to_string().contains("同时被"));
    }

    #[test]
    fn rate_limit_above_ceiling_is_rejected() {
        let dir = project("feature-rate-ceiling");
        write(
            dir.path(),
            "src/features/checkin/feature.json",
            r#"{ "id": "checkin", "rateLimit": { "perMinute": 6001 } }"#,
        );
        let error = FeatureRegistry::load(dir.path()).expect_err("must reject");
        assert!(error.to_string().contains("rateLimit.perMinute"));
    }

    fn state(id: &str, commands: &[&str], enabled: bool) -> FeatureState {
        FeatureState {
            id: id.to_owned(),
            name: id.to_owned(),
            description: String::new(),
            default_enabled: true,
            commands: commands
                .iter()
                .map(|command| (*command).to_owned())
                .collect(),
            capabilities: Vec::new(),
            enabled,
            config: serde_json::json!({}),
        }
    }

    #[test]
    fn route_command_prefers_enabled_features_and_strips_slash() {
        let states = vec![
            state("checkin", &["签到", "checkin"], false),
            state("system", &["帮助"], true),
        ];
        let hit = route_command("/帮助 功能", &states).expect("help should route");
        assert_eq!(hit.feature_id, "system");
        assert_eq!(hit.name, "帮助");
        assert_eq!(hit.args, "功能");

        assert!(
            route_command("/签到", &states).is_none(),
            "disabled feature must not route"
        );
        assert!(
            route_command("@hbot /帮助", &states).is_some(),
            "mention prefix should be stripped"
        );
    }

    #[test]
    fn route_command_leaves_plain_chat_unrouted() {
        let states = vec![state("system", &["帮助"], true)];
        assert!(route_command("", &states).is_none());
        assert!(route_command("   ", &states).is_none());
        assert!(route_command("@hbot", &states).is_none());
        assert!(route_command("/", &states).is_none());
        assert!(route_command("今天天气不错", &states).is_none());
        assert!(route_command("/帮", &states).is_none(), "命令必须完全匹配");
        let hit = route_command("/帮助", &states).expect("无参数也应命中");
        assert!(hit.args.is_empty());
        assert_eq!(hit.raw, "/帮助");
    }

    #[test]
    fn feature_slot_replaces_and_clears_snapshots() {
        let slot = FeatureSlot::default();
        assert!(slot.states().is_empty());
        assert!(slot.get("checkin").is_none());

        slot.set(vec![state("checkin", &["签到"], true)]);
        assert_eq!(slot.states().len(), 1);
        assert!(slot.get("checkin").expect("should exist").enabled);

        // 每条事件覆盖：上一条消息的开关不能泄漏到这一条。
        slot.set(vec![state("checkin", &["签到"], false)]);
        assert!(!slot.get("checkin").expect("should exist").enabled);

        slot.reset();
        assert!(slot.states().is_empty());
        assert!(slot.get("checkin").is_none());
    }

    #[test]
    fn rate_limiter_counts_conversation_and_user() {
        let limiter = FeatureRateLimiter::default();
        let limits = FeatureRateLimit {
            per_minute: 3,
            per_user_per_minute: 1,
        };
        assert_eq!(
            limiter.check("checkin", "c1", "u1", limits, 1_000),
            RateDecision::Allow
        );
        assert_eq!(
            limiter.check("checkin", "c1", "u1", limits, 1_001),
            RateDecision::Limited,
            "同一用户第二次应被个人额度拦下"
        );
        assert_eq!(
            limiter.check("checkin", "c1", "u2", limits, 1_002),
            RateDecision::Allow,
            "另一个用户不应受 u1 的个人额度影响"
        );
        assert_eq!(
            limiter.check("checkin", "c1", "u3", limits, 1_003),
            RateDecision::Allow,
            "会话总额度还剩一个名额"
        );
        assert_eq!(
            limiter.check("checkin", "c1", "u4", limits, 1_004),
            RateDecision::Limited,
            "会话总额度三分钟后应被拦下"
        );
    }

    #[test]
    fn rate_limiter_window_slides() {
        let limiter = FeatureRateLimiter::default();
        let limits = FeatureRateLimit {
            per_minute: 0,
            per_user_per_minute: 1,
        };
        assert_eq!(
            limiter.check("checkin", "c1", "u1", limits, 0),
            RateDecision::Allow
        );
        assert_eq!(
            limiter.check("checkin", "c1", "u1", limits, RATE_WINDOW_MS - 1),
            RateDecision::Limited
        );
        assert_eq!(
            limiter.check("checkin", "c1", "u1", limits, RATE_WINDOW_MS),
            RateDecision::Allow,
            "满一分钟应滑动出窗口"
        );
    }
}
