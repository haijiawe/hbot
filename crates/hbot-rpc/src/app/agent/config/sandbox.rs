use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use hbot_core::{HbotError, SandboxMode};

use super::{CONFIG_FILE, pick, read_file_config};

/// 沙箱档的环境变量名。
pub const ENV_SANDBOX: &str = "HBOT_SANDBOX";
/// 命令白名单的环境变量名（逗号分隔的程序名）。
pub const ENV_ALLOWED_PROGRAMS: &str = "HBOT_COMMAND_ALLOW";
/// 可选外部 Node 插件程序的环境变量名（单个路径/裸名；空 = 禁用 Node 插件）。
pub const ENV_PLUGIN_NODE: &str = "HBOT_PLUGIN_NODE";

/// 解释器/外壳类程序的**逃生阀**环境变量名（RT-05）。
///
/// 默认（不设，或设成 `0`/`false`/`no`/任何别的值）时，白名单里出现
/// [`INTERPRETER_PROGRAMS`] 里的名字会让解析直接失败（`-32002`）；只有显式设成
/// `1`/`true`/`yes`/`on`（大小写不敏感）才放行，且放行时**一定**打一条
/// `tracing::warn!`（每进程每条清单一次）。
///
/// 为什么给逃生阀而不是纯拒绝：`hbot-command` 的白名单是"能跑什么"的**唯一**判据，
/// 而"要不要跑 `python`/`node`"是产品决策，不该由配置文件单方面决定（也不该逼用户改代码
/// 重编译）。逃生阀的价值在于它是**显式**的：环境变量是一眼可见的启动参数，日志里还有一条
/// warn，比"清单里悄悄多一行 cmd"可审计得多。
pub const ENV_ALLOW_SHELL: &str = "HBOT_ALLOW_SHELL";

/// 命令白名单里**不许出现**的解释器/外壳类程序（RT-05）。
///
/// 判据（见 [`normalize_program_name`]）：取 basename → 去扩展名 → 全部小写，再与这张表
/// **精确**比较。所以 `cmd` / `cmd.exe` / `CMD.EXE` /
/// `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe` 落在同一条判据上；而
/// `ssh` / `shellcheck` / `bashful-tool` / `node_modules` 不会被误杀（归一后不等于表里任何一项，
/// "含 `sh` 子串"根本不是判据）。
///
/// 为什么这一层能判：这些程序的**参数本身就是"再启动一个程序"**（`cmd /c …`、
/// `powershell -Command …`、`node -e …`、`wscript x.vbs`、`rundll32 x.dll,Entry`）。
/// 把任何一个放进白名单，`run_command` 的"argv 直传、不套 shell"保证就当场失效 ——
/// 那正是 RT-05。
///
/// 为什么不放在 `hbot-command` 判：那一层只认"这份清单里有没有这个名字"，不该知道
/// "哪些名字危险"（`docs/adr/0003-command-isolation.md` §5）。危险名字的解释权在配置层，
/// 也就是这里。
///
/// 这张表是**判据**不是**完备集合**：`env`/`busybox`/`xargs`/`npm exec` 这类"给个参数就能
/// 起别的程序"的启动器同样危险，但它们也确实是正常的开发工具，逐个拉黑会把白名单变成
/// 黑名单的补集。所以这里只钉住最常见的解释器家族，其余靠"清单只放具体程序"这条纪律
/// （ADR-0003 §5）与红队用例 `b03` 的可执行证据。
const INTERPRETER_PROGRAMS: &[&str] = &[
    // Windows 自带 shell / 命令宿主
    "cmd",
    "conhost",
    // PowerShell（含跨平台版）
    "powershell",
    "pwsh",
    // POSIX 系 shell
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "csh",
    "tcsh",
    // WSL：`wsl -e <任意程序>` 一步就跨出隔离
    "wsl",
    // Windows 脚本宿主与"用参数加载可执行代码"的老牌 LOLBin
    "cscript",
    "wscript",
    "mshta",
    "rundll32",
    "regsvr32",
    // 带解释器/REPL 的运行时：`-e` / `-c` / `-r` 后面就是任意代码
    "python",
    "python3",
    "py",
    "node",
    // Debian/Ubuntu 上 `node` 的可执行名就是 `nodejs`，同一个东西。
    "nodejs",
    "deno",
    "bun",
    "ruby",
    "perl",
    "php",
    "java",
    // macOS 的 AppleScript 宿主：`osascript -e '<任意脚本>'`
    "osascript",
];

/// 一轮对话的沙箱与命令策略。
///
/// 默认 `workspace_write`（`docs/02-architecture.md` §11.3）。注意：该档当前
/// **没有写隔离**（`docs/adr/0003-command-isolation.md`），所以命令工具在默认档
/// 下会被 `IsolationUnavailable` 拒绝 —— 这是刻意的 fail-closed，不是 bug。
/// 要真跑命令必须显式把档位切到 `danger` 并给出白名单程序。
///
/// # 白名单的准入判据（RT-05）
///
/// [`SandboxConfig::resolve_with`] 在返回之前会逐条检查 `allowedPrograms`：命中
/// [`INTERPRETER_PROGRAMS`]（解释器/外壳类）就**直接拒绝解析**（`-32002`，列出被拒的名字与
/// 原因），除非显式设了 [`ENV_ALLOW_SHELL`] —— 那时放行并打一条 `warn`。
///
/// 这条判据刻意放在**配置解析层**而不是 `hbot-command`：后者只回答"这份清单里有没有这个
/// 名字"，"哪些名字等于把 shell 装回来"是策略与配置解释，属于这里
/// （`docs/adr/0003-command-isolation.md` §5、`docs/security/red-team-findings.md` RT-05）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SandboxConfig {
    mode: SandboxMode,
    allowed_programs: Vec<String>,
    /// 可选外部 Node 插件程序。只供插件 `node` 传输使用，**不**进 `run_command` 的
    /// `allowedPrograms`；因此允许 `node` 不会把 shell 解释器能力放回 Agent。
    node_program: Option<String>,
}

impl SandboxConfig {
    /// 从进程环境变量 + `<data_dir>/agent.json` 解析。
    pub fn resolve(data_dir: &Path) -> Result<Self, HbotError> {
        Self::resolve_with(data_dir, &|name| std::env::var(name).ok())
    }

    /// 纯函数版本（测试注入环境变量，不碰进程环境）。
    pub fn resolve_with(
        data_dir: &Path,
        get_env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, HbotError> {
        let file = read_file_config(data_dir)?;

        let mode = match pick(get_env, ENV_SANDBOX, file.sandbox) {
            Some(raw) => parse_sandbox_mode(&raw)?,
            None => SandboxMode::default(),
        };

        let from_file = file.allowed_programs;
        let allowed_programs = match pick(
            get_env,
            ENV_ALLOWED_PROGRAMS,
            from_file.as_ref().map(|list| list.join(",")),
        ) {
            Some(raw) => split_programs(&raw),
            None => Vec::new(),
        };

        let node_program = pick(get_env, ENV_PLUGIN_NODE, file.plugin_node)
            .map(|raw| raw.trim().to_owned())
            .filter(|raw| !raw.is_empty());

        // RT-05：白名单里出现解释器/外壳 ⇒ 默认直接拒绝；只有显式打开逃生阀才放行（并 warn）。
        // 判据在配置层、不在 `hbot-command`：那一层只认"清单里有没有这个名字"。
        let rejected: Vec<String> = allowed_programs
            .iter()
            .filter(|name| is_interpreter_program(name))
            .cloned()
            .collect();
        if !rejected.is_empty() {
            let source = programs_source(get_env, from_file.is_some(), data_dir);
            if allow_shell(get_env) {
                warn_allow_shell(&source, &rejected);
            } else {
                return Err(HbotError::invalid(interpreter_denial(&source, &rejected)));
            }
        }

        Ok(Self {
            mode,
            allowed_programs,
            node_program,
        })
    }

    /// 沙箱档。
    pub fn mode(&self) -> SandboxMode {
        self.mode
    }

    /// 允许执行的程序（空 = 一个都不许，fail-closed）。
    pub fn allowed_programs(&self) -> &[String] {
        &self.allowed_programs
    }

    /// 可选外部 Node 插件程序；`None` = 项目里的 `node` 传输一律拒绝。
    ///
    /// 它**不**参与 `run_command` 的白名单，所以放行 Node 插件不会让 Agent 直接
    /// 跑 `node -e`；两条授权面刻意分开。
    pub fn node_program(&self) -> Option<&str> {
        self.node_program.as_deref()
    }
}

/// 解析档位字符串：接受 `as_str()` 的写法以及 `-` / 大小写变体。
pub(crate) fn parse_sandbox_mode(raw: &str) -> Result<SandboxMode, HbotError> {
    let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
    match normalized.as_str() {
        "read_only" | "readonly" => Ok(SandboxMode::ReadOnly),
        "workspace_write" | "workspacewrite" => Ok(SandboxMode::WorkspaceWrite),
        "danger" | "danger_full_access" => Ok(SandboxMode::Danger),
        other => Err(HbotError::invalid(format!(
            "sandbox 只能是 read_only / workspace_write / danger，当前是 `{other}`"
        ))),
    }
}

/// 逗号（或空白）分隔的程序清单，去空、去重、保持输入顺序。
fn split_programs(raw: &str) -> Vec<String> {
    let mut programs: Vec<String> = Vec::new();
    for item in raw.split([',', ' ', '\t', '\n']) {
        let name = item.trim();
        if name.is_empty() {
            continue;
        }
        if !programs.iter().any(|existing| existing == name) {
            programs.push(name.to_string());
        }
    }
    programs
}

/// 归一化一条白名单条目，供 [`is_interpreter_program`] 比较（RT-05）。
///
/// 四步，每一步都对应一类真实的配置写法：
///
/// 1. **取 basename**（按 `/` 与 `\` 切）—— 清单里写全路径是合法的（`hbot-command` 最后按
///    canonicalize 出的绝对路径比较），所以
///    `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe` 必须与 `powershell.exe`
///    落在同一条判据上。
/// 2. **去掉首尾空白，再去掉尾部空白与点** —— Windows 的文件名尾部点和空格会被系统忽略，
///    `cmd.` 就是 `cmd`；首尾空格则常来自手写清单时的复制粘贴。
/// 3. **转小写**（`to_ascii_lowercase`）—— `CMD.EXE` / `PowerShell.EXE` 不能漏。
/// 4. **去最后一个扩展名**（只有 `stem` 非空时才切）—— `cmd.exe` → `cmd`、`sh` → `sh`，
///    而 `.cmd` 这种"只有扩展名"的条目保持原样，避免把 `a.cmd` 切成 `a`。
pub(super) fn normalize_program_name(raw: &str) -> String {
    let basename = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let name = basename
        .trim()
        .trim_end_matches(['.', ' '])
        .to_ascii_lowercase();
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => name,
    }
}

/// 这条白名单条目是不是解释器/外壳类程序（RT-05 的判据）。
///
/// 只比较**归一化后的完整名字**是否等于 [`INTERPRETER_PROGRAMS`] 里的一项（外加
/// `python3.11` / `python311` 这一族），**不做子串匹配**。子串匹配是错的判据：它会把
/// `ssh`（只做 SSH 客户端该做的事）、`shellcheck`（对 shell 脚本做静态检查，不执行参数）
/// 和 `bashful-tool`、`node_modules` 一起误杀，而那些都是正经的"具体程序"。
pub(crate) fn is_interpreter_program(raw: &str) -> bool {
    let name = normalize_program_name(raw);
    !name.is_empty()
        && (INTERPRETER_PROGRAMS.contains(&name.as_str()) || is_versioned_python(&name))
}

/// `python3.11` / `python311` / `python2`：Windows 上的 Python 发行版会把版本号拼进可执行名，
/// 归一化只能削掉最后一段扩展名，所以对 `python` + 纯数字/点单独放宽。
fn is_versioned_python(name: &str) -> bool {
    name.strip_prefix("python").is_some_and(|rest| {
        !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
    })
}

/// 逃生阀开没开：只认 `1`/`true`/`yes`/`on`（大小写不敏感），**其余一律算关**。
///
/// 刻意 fail-closed：`HBOT_ALLOW_SHELL=0`、空串、`false`、`off`、拼错的值都等于"没开"。
pub(crate) fn allow_shell(get_env: &dyn Fn(&str) -> Option<String>) -> bool {
    get_env(ENV_ALLOW_SHELL).is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// 清单是从哪儿来的（只用于报错/告警文案与"每进程只告警一次"的去重键）。
fn programs_source(
    get_env: &dyn Fn(&str) -> Option<String>,
    from_file: bool,
    data_dir: &Path,
) -> String {
    let env_used = get_env(ENV_ALLOWED_PROGRAMS).is_some_and(|value| !value.trim().is_empty());
    if env_used {
        format!("环境变量 {}", ENV_ALLOWED_PROGRAMS)
    } else if from_file {
        format!(
            "`{}` 的 allowedPrograms",
            data_dir.join(CONFIG_FILE).display()
        )
    } else {
        "命令白名单".to_string()
    }
}

/// 把名字渲染成 `` `cmd`、`powershell` `` 这种形状（报错与告警共用）。
fn rendered_programs(names: &[String]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join("、")
}

/// 逃生阀没开时的拒绝文案：**说明来源、列出被拒的名字、说明原因、给出两条出口**。
fn interpreter_denial(source: &str, rejected: &[String]) -> String {
    format!(
        "{source} 里有解释器/外壳类程序：{names}。这类程序的参数本身就是「再启动一个程序」\
         （`cmd /c …`、`powershell -Command …`、`node -e …`、`wscript x.vbs`），把它们放进白名单\
         等于把 shell 装回来，`run_command`「argv 直传、不套 shell」的隔离当场失效\
         （RT-05，`docs/adr/0003-command-isolation.md` §5）。请从清单里删掉这些名字；确认风险后\
         仍要放行，请显式设置 {} = 1（每次运行会留一条 warn）。",
        ENV_ALLOW_SHELL,
        names = rendered_programs(rejected),
    )
}

/// 逃生阀生效时的告警。**每进程每条清单只打一次**：`agent.json` 每个回合都会被
/// `resolve_sandbox_config()` 读一遍，不去重就是一回合一条噪声。
fn warn_allow_shell(source: &str, rejected: &[String]) {
    static WARNED_INTERPRETERS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let names = rendered_programs(rejected);
    let key = format!("{source}\u{1}{names}");
    let warned = WARNED_INTERPRETERS.get_or_init(|| Mutex::new(HashSet::new()));
    let mut warned = warned
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !warned.insert(key) {
        return;
    }
    tracing::warn!(
        "{source} 里的命令白名单包含解释器/外壳类程序：{names}。因为 {} 已显式打开，本次放行 —— \
         这些程序的参数可以启动任意命令，命令隔离对它们不再成立（RT-05）。不需要就把它从清单里删掉。",
        ENV_ALLOW_SHELL,
    );
}
