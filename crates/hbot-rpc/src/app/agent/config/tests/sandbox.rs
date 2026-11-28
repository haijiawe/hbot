use hbot_core::SandboxMode;

use crate::app::test_support::TempDir;

use super::super::sandbox::{is_interpreter_program, normalize_program_name};
use super::super::*;
use super::{empty_env, env_of};

#[test]
fn sandbox_defaults_to_workspace_write_without_programs() {
    let dir = TempDir::new("sandbox-config-default");
    let config = SandboxConfig::resolve_with(dir.path(), &empty_env()).expect("默认档");
    assert_eq!(config.mode(), SandboxMode::WorkspaceWrite);
    assert!(
        config.allowed_programs().is_empty(),
        "默认一个程序都不许：fail-closed"
    );
}

#[test]
fn sandbox_reads_env_and_normalises_spellings() {
    let dir = TempDir::new("sandbox-config-env");
    for (raw, expected) in [
        ("read_only", SandboxMode::ReadOnly),
        ("readonly", SandboxMode::ReadOnly),
        ("workspace-write", SandboxMode::WorkspaceWrite),
        ("DANGER", SandboxMode::Danger),
    ] {
        let pairs = [(ENV_SANDBOX, raw)];
        let env = env_of(&pairs);
        let config = SandboxConfig::resolve_with(dir.path(), &env).expect("合法档位");
        assert_eq!(config.mode(), expected, "`{raw}` 应解析成 {expected:?}");
    }
}

#[test]
fn sandbox_rejects_unknown_mode_instead_of_defaulting() {
    let dir = TempDir::new("sandbox-config-bad");
    let env = env_of(&[(ENV_SANDBOX, "yolo")]);
    let error = SandboxConfig::resolve_with(dir.path(), &env).expect_err("非法档位");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("sandbox"));
}

#[test]
fn allowed_programs_are_split_deduped_and_kept_in_order() {
    let dir = TempDir::new("sandbox-config-programs");
    let env = env_of(&[
        (ENV_SANDBOX, "danger"),
        // 夹具刻意不用 `node`：它命中 RT-05 的解释器判据，会被拒（见下面的用例）。
        (ENV_ALLOWED_PROGRAMS, " git, cargo ,,git\nrustc "),
    ]);
    let config = SandboxConfig::resolve_with(dir.path(), &env).expect("白名单");
    assert_eq!(config.allowed_programs(), ["git", "cargo", "rustc"]);
}

#[test]
fn plugin_node_is_a_separate_grant_from_the_shell_allowlist() {
    let dir = TempDir::new("sandbox-plugin-node");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"sandbox":"danger","allowedPrograms":["git"],"pluginNode":"node"}"#,
    )
    .expect("写配置");
    let config =
        SandboxConfig::resolve_with(dir.path(), &empty_env()).expect("pluginNode 不该被 RT-05 拒");
    assert_eq!(
        config.allowed_programs(),
        ["git"],
        "node 不能混进命令白名单"
    );
    assert_eq!(config.node_program(), Some("node"));
}

#[test]
fn node_in_allowed_programs_is_still_rejected_even_with_plugin_node() {
    let dir = TempDir::new("sandbox-plugin-node-nope");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"sandbox":"danger","allowedPrograms":["node"],"pluginNode":"node"}"#,
    )
    .expect("写配置");
    let error = SandboxConfig::resolve_with(dir.path(), &empty_env())
        .expect_err("node 不能借 pluginNode 混进命令白名单");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("`node`"), "{error}");
}

#[test]
fn plugin_node_defaults_to_off() {
    let dir = TempDir::new("sandbox-plugin-node-off");
    let config = SandboxConfig::resolve_with(dir.path(), &empty_env()).expect("空配置");
    assert_eq!(
        config.node_program(),
        None,
        "不写 pluginNode 就禁用 Node 插件"
    );
}

// ---- RT-05：白名单里不许出现解释器/外壳类程序 -------------------------------

#[test]
fn interpreter_names_normalise_to_a_bare_basename() {
    // 判据的四个步骤各来一条：basename / 去尾部点与空格 / 小写 / 去扩展名。
    for (raw, expected) in [
        (
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            "powershell",
        ),
        ("/usr/local/bin/bash", "bash"),
        ("  CMD.EXE  ", "cmd"),
        ("PowerShell", "powershell"),
        ("cmd.", "cmd"),
        (r"\\?\C:\Windows\System32\cmd.exe", "cmd"),
        ("python3.11", "python3"),
        ("node_modules", "node_modules"),
        ("a.cmd", "a"),
        // 只有扩展名的条目不能被切成空串。
        (".cmd", ".cmd"),
        ("", ""),
    ] {
        assert_eq!(normalize_program_name(raw), expected, "归一化 `{raw}`");
    }
}

#[test]
fn interpreters_are_rejected_by_default_and_named_in_the_error() {
    let dir = TempDir::new("rt05-reject-env");
    let env = env_of(&[
        (ENV_SANDBOX, "danger"),
        (ENV_ALLOWED_PROGRAMS, "git,cmd,powershell,py"),
    ]);
    let error = SandboxConfig::resolve_with(dir.path(), &env).expect_err("解释器必须被拒");
    assert_eq!(error.code(), -32002, "拒绝走 -32002");
    let message = error.to_string();
    // 被拒的名字要逐个回显（用户得知道删哪一行）。
    for name in ["cmd", "powershell", "py"] {
        assert!(
            message.contains(&format!("`{name}`")),
            "要列出 `{name}`：{message}"
        );
    }
    // 通过的名字不该被点名。
    assert!(!message.contains("`git`"), "不该误报 git：{message}");
    // 要说清来源、原因与逃生阀，否则用户只能猜。
    assert!(
        message.contains(ENV_ALLOWED_PROGRAMS),
        "要说明来源：{message}"
    );
    assert!(message.contains(ENV_ALLOW_SHELL), "要给出逃生阀：{message}");
    assert!(message.contains("RT-05"), "要指向发现编号：{message}");
}

#[test]
fn windows_full_path_interpreter_is_recognised_from_the_env_list() {
    let dir = TempDir::new("rt05-reject-fullpath");
    // 全路径（无空格，能过 split_programs）：白名单最后是按绝对路径比较的，
    // 所以"写全路径"是最容易被当成绕过手段的写法。
    let env = env_of(&[
        (ENV_SANDBOX, "danger"),
        (
            ENV_ALLOWED_PROGRAMS,
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        ),
    ]);
    let error = SandboxConfig::resolve_with(dir.path(), &env).expect_err("全路径也要拒");
    assert_eq!(error.code(), -32002);
    let message = error.to_string();
    assert!(
        message.contains("WindowsPowerShell"),
        "要回显用户写的那一行：{message}"
    );
}

#[test]
fn windows_full_path_with_spaces_is_recognised_from_agent_json() {
    let dir = TempDir::new("rt05-reject-fullpath-file");
    // 带空格的全路径只能从 agent.json 的数组进来（环境变量按空白切分）。
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"sandbox":"danger","allowedPrograms":["C:/Program Files/PowerShell/7/pwsh.exe","git"]}"#,
    )
    .expect("写配置");
    let error =
        SandboxConfig::resolve_with(dir.path(), &empty_env()).expect_err("全路径 pwsh 要拒");
    assert_eq!(error.code(), -32002);
    let message = error.to_string();
    assert!(message.contains("pwsh.exe"), "要回显被拒的名字：{message}");
    // 来源要说清是哪个 agent.json，否则多 data_dir 的部署里没法定位。
    assert!(message.contains("agent.json"), "要说明来源文件：{message}");
    assert!(message.contains("allowedPrograms"), "{message}");
}

#[test]
fn interpreter_matching_is_case_insensitive_and_extension_agnostic() {
    for raw in [
        "CMD.EXE",
        "Cmd",
        "PWSH.EXE",
        "PowerShell.exe",
        "sh",
        "BASH.EXE",
        "Python",
        "python3",
        "python311",
        "python3.11",
        "node.exe",
        "nodejs",
        "wsl.exe",
        "conhost.exe",
        "cscript",
        "wscript.exe",
        "mshta.exe",
        "rundll32.exe",
        "regsvr32.exe",
        "java.exe",
        "osascript",
    ] {
        assert!(is_interpreter_program(raw), "`{raw}` 应被判为解释器/外壳");
    }
}

#[test]
fn concrete_programs_are_not_flagged() {
    // 反向不误杀：子串里含 "sh"/"node" 不等于"是解释器"。
    for raw in [
        "git",
        "cargo",
        "rustc",
        "ssh",
        "shellcheck",
        "bashful-tool",
        "node_modules",
        "shasum",
        "crashreporter",
        "C:\\tools\\git.exe",
        "/usr/bin/git",
    ] {
        assert!(!is_interpreter_program(raw), "`{raw}` 是具体程序，不该被拦");
    }

    // 并且真的能从解析层过：清单原样保留。
    let dir = TempDir::new("rt05-reverse");
    let env = env_of(&[
        (ENV_SANDBOX, "danger"),
        (
            ENV_ALLOWED_PROGRAMS,
            "git,cargo,ssh,shellcheck,bashful-tool",
        ),
    ]);
    let config = SandboxConfig::resolve_with(dir.path(), &env).expect("具体程序要能用");
    assert_eq!(
        config.allowed_programs(),
        ["git", "cargo", "ssh", "shellcheck", "bashful-tool"]
    );
}

#[test]
fn escape_hatch_keeps_the_names_and_only_accepts_explicit_truthy_values() {
    let dir = TempDir::new("rt05-hatch");
    // 非显式的真值一律当"没开"：拼错、`0`、`false`、空串都是 fail-closed。
    for value in ["0", "false", "no", "off", "", "shell", "maybe"] {
        let pairs = [
            (ENV_SANDBOX, "danger"),
            (ENV_ALLOWED_PROGRAMS, "cmd"),
            (ENV_ALLOW_SHELL, value),
        ];
        let env = env_of(&pairs);
        let error = match SandboxConfig::resolve_with(dir.path(), &env) {
            Ok(_) => panic!("`{ENV_ALLOW_SHELL}={value}` 不该打开逃生阀"),
            Err(error) => error,
        };
        assert_eq!(error.code(), -32002);
    }
    // 显式真值才放行，而且放行**不删名字**（否则命令层拿到空清单会全拒，症状很迷惑）。
    for value in ["1", "true", "TRUE", "Yes", "on"] {
        let pairs = [
            (ENV_SANDBOX, "danger"),
            (ENV_ALLOWED_PROGRAMS, "cmd,git"),
            (ENV_ALLOW_SHELL, value),
        ];
        let env = env_of(&pairs);
        let config = match SandboxConfig::resolve_with(dir.path(), &env) {
            Ok(config) => config,
            Err(error) => panic!("`{ENV_ALLOW_SHELL}={value}` 应打开逃生阀：{error}"),
        };
        assert_eq!(config.allowed_programs(), ["cmd", "git"]);
    }
}

#[test]
fn sandbox_reads_agent_json_when_env_is_absent() {
    let dir = TempDir::new("sandbox-config-file");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"sandbox":"danger","allowedPrograms":["cargo"]}"#,
    )
    .expect("写配置");
    let config = SandboxConfig::resolve_with(dir.path(), &empty_env()).expect("文件配置");
    assert_eq!(config.mode(), SandboxMode::Danger);
    assert_eq!(config.allowed_programs(), ["cargo"]);
}
