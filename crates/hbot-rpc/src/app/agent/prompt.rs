use hbot_agent::{MAX_TOOL_OUTPUT_BYTES, PromptContext, SandboxMode, ToolRegistry, system_prompt};
use hbot_workspace::Workspace;

/// 项目规则文件（拼进 system prompt 的项目内约定）。
pub const PROJECT_RULES_FILE: &str = "AGENTS.md";

/// 项目规则注入上限（字符）：避免把整本手册塞进每一轮请求。
pub const MAX_PROJECT_RULES_CHARS: usize = 32 * 1024;

/// 拼本轮 system prompt。
pub(super) fn build_system_prompt(
    registry: &ToolRegistry,
    workspace: &Workspace,
    sandbox: SandboxMode,
    max_steps: u32,
    project_rules: Option<String>,
) -> String {
    system_prompt(&PromptContext {
        workspace_root: workspace.root().display().to_string(),
        sandbox,
        tools: registry.names(),
        max_steps,
        max_tool_output_chars: MAX_TOOL_OUTPUT_BYTES,
        project_rules,
    })
}

/// 读项目根的 `AGENTS.md`（有就注入，超长截断）。
///
/// 这是同步 IO：调用方必须在 [`AppState::blocking`] 里调用它，
/// 不要在 async 任务里直接读。
pub fn read_project_rules(workspace: &Workspace) -> Option<String> {
    let path = workspace.root().join(PROJECT_RULES_FILE);
    let text = std::fs::read_to_string(&path).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().count() <= MAX_PROJECT_RULES_CHARS {
        return Some(trimmed.to_string());
    }
    let mut truncated: String = trimmed.chars().take(MAX_PROJECT_RULES_CHARS).collect();
    truncated.push_str("\n…（项目规则过长已截断）");
    Some(truncated)
}
