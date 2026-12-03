//! 产品内 Agent 的项目创建工具面。
//!
//! 只生成并登记项目，**不切换当前 workspace**。原因不是实现取巧：项目切换
//! 会停掉旧项目的 Bot，而当前编辑器里可能还有没保存的缓冲区；Agent 看不到
//! 前端的 dirty 状态，替用户切换就等于把“保存到哪个项目”变成不确定。
//!
//! 因此这里复用 `project_create` 的 Phase 1/2（脚手架 + 落库），跳过 Phase 3
//! （`open_project`）。返回值明确 `opened=false`，由模型告诉用户用「打开项目」
//! 输入这个路径；打开后再用 `bot_start`，与 UI 新建项目走同一条运行链路。

use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;

use async_trait::async_trait;
use hbot_agent::{Risk, Tool, ToolCtx, ToolOutput, ToolRegistry};
use hbot_core::HbotError;
use serde_json::{Value, json};

use crate::app::AppState;

/// 脚手架是同步文件 IO；留足余量，但不把整个回合拖死。
const CREATE_TIMEOUT: Duration = Duration::from_secs(60);

/// 建项目的入参（已从工具参数解析成契约类型）。
#[derive(Debug)]
pub(crate) struct CreateRequest {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) template: Option<String>,
    pub(crate) preset: Option<String>,
}

/// 项目工具的控制端口；工具只认它，不直接碰 `AppState`。
#[async_trait]
pub(crate) trait ProjectControl: Send + Sync {
    async fn create(&self, request: CreateRequest) -> Result<Value, HbotError>;
}

/// 生产实现：转调现有 `project_create` 的“生成 + 登记”两段。
pub(crate) struct StateProjectControl {
    state: Weak<AppState>,
}

impl StateProjectControl {
    pub(crate) fn new(state: Weak<AppState>) -> Self {
        Self { state }
    }

    fn state(&self) -> Result<Arc<AppState>, HbotError> {
        self.state
            .upgrade()
            .ok_or_else(|| HbotError::internal("宿主已经关闭：项目工具无法继续"))
    }
}

#[async_trait]
impl ProjectControl for StateProjectControl {
    async fn create(&self, request: CreateRequest) -> Result<Value, HbotError> {
        let state = self.state()?;
        let summary = crate::app::handlers::system::create_project_with(
            &state,
            request.path,
            request.name,
            request.template,
            request.preset,
            false,
        )
        .await?;
        Ok(json!({
            "path": user_facing_path(&summary.path),
            "name": summary.name,
            "entry": summary.entry,
            "opened": false,
            "next": "项目已生成并登记，但当前 workspace 没有切换。\
                     请用「打开项目」输入 path，打开后再用 bot_start 启动；\
                     这样不会把当前项目里未保存的编辑切走。",
        }))
    }
}

pub(crate) struct ProjectCreateTool {
    control: Arc<dyn ProjectControl>,
}

impl ProjectCreateTool {
    pub(crate) fn new(control: Arc<dyn ProjectControl>) -> Self {
        Self { control }
    }
}

#[async_trait]
impl Tool for ProjectCreateTool {
    fn name(&self) -> &str {
        "project_create"
    }

    fn description(&self) -> &str {
        "在当前宿主生成并登记一个完整项目（hbot.json、src/main.ts、功能包、\
         tsconfig、hbot.d.ts、AGENTS.md、bots.json）。不会切换当前项目，\
         返回 path/name/entry/opened=false；必须让用户用「打开项目」打开 path 后，\
         才能用 bot_start 启动它。path 必须是绝对路径，且目标目录不存在或为空；\
         preset 与 template 二选一。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "新项目的绝对路径；目录不存在或为空时才允许，非空目录一个字节都不动"
                },
                "name": {
                    "type": "string",
                    "description": "项目名称；会写进 hbot.json 与 bots.json"
                },
                "preset": {
                    "type": "string",
                    "description": "Bot 类型 preset id，例如 support-kb / community-admin / game-economy；与 template 二选一"
                },
                "template": {
                    "type": "string",
                    "description": "起始模板 id，例如 chat / community / game；与 preset 二选一"
                }
            },
            "required": ["path", "name"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn timeout(&self) -> Duration {
        CREATE_TIMEOUT
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let request = parse_create(&args)?;
        match self.control.create(request).await {
            Ok(value) => Ok(ToolOutput::text(value.to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

/// 去掉 Windows canonicalize 的 `\\?\` 前缀，给用户一个能直接粘贴的路径。
fn user_facing_path(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(unc) => format!(r"\\{unc}"),
            None => rest.to_owned(),
        },
        None => path.to_owned(),
    }
}

fn parse_create(args: &Value) -> Result<CreateRequest, HbotError> {
    let object = args
        .as_object()
        .ok_or_else(|| HbotError::invalid("project_create 参数必须是对象"))?;
    let path = object
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| HbotError::invalid("project_create: path 不能为空"))?
        .to_owned();
    if !Path::new(&path).is_absolute() {
        return Err(HbotError::invalid(
            "project_create: path 必须是绝对路径（当前工作目录不是项目根，相对路径会建到宿主进程的 cwd）",
        ));
    }
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| HbotError::invalid("project_create: name 不能为空"))?
        .to_owned();
    let template = optional_string(object, "template")?;
    let preset = optional_string(object, "preset")?;
    if template.is_some() && preset.is_some() {
        return Err(HbotError::invalid(
            "project_create: preset 与 template 只能二选一",
        ));
    }
    Ok(CreateRequest {
        path,
        name,
        template,
        preset,
    })
}

fn optional_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<String>, HbotError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                Err(HbotError::invalid(format!(
                    "project_create: {key} 不能为空串"
                )))
            } else {
                Ok(Some(trimmed.to_owned()))
            }
        }
        Some(_) => Err(HbotError::invalid(format!(
            "project_create: {key} 必须是字符串"
        ))),
    }
}

/// 工具名（测试与提示词诊断用）。
#[cfg(test)]
pub(crate) const TOOL_NAMES: [&str; 1] = ["project_create"];

/// 把项目工具注册进注册表；未接线时调用方不该调用本函数。
pub(crate) fn register_tools(registry: &mut ToolRegistry, control: Arc<dyn ProjectControl>) {
    registry.register(Arc::new(ProjectCreateTool::new(control)));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use hbot_agent::Tool;
    use hbot_core::SandboxMode;
    use serde_json::json;

    use super::*;

    async fn state_with_project(label: &str) -> (crate::app::test_support::TempDir, Arc<AppState>) {
        let dir = crate::app::test_support::TempDir::new(label);
        let project = dir.path().join("project");
        std::fs::create_dir_all(project.join("src")).expect("项目目录");
        std::fs::write(
            project.join("src").join("main.ts"),
            "import { defineBot } from 'hbot';\n\
             export default defineBot({ async onMessage() {} });\n",
        )
        .expect("handler");
        std::fs::write(
            project.join("hbot.json"),
            "{\"name\":\"current\",\"entry\":\"src/main.ts\",\"platform\":{\"kind\":\"local\"}}\n",
        )
        .expect("hbot.json");
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).expect("数据目录");
        let state = Arc::new(
            AppState::open(
                &data,
                Arc::new(hbot_adapters::SystemClock),
                Arc::new(crate::app::ids::UuidIds),
            )
            .expect("打开 AppState"),
        );
        state.open_project(&project).await.expect("打开项目");
        state.wire_agent_project();
        (dir, state)
    }

    fn ctx<'a>(
        workspace: Arc<hbot_workspace::Workspace>,
        cancel: &'a hbot_agent::CancellationToken,
    ) -> ToolCtx<'a> {
        ToolCtx {
            workspace,
            sandbox: SandboxMode::WorkspaceWrite,
            cancel,
            session_id: hbot_core::SessionId::from_uuid(uuid::Uuid::nil()),
            call_id: "project-create-test",
            edits: None,
            command: None,
            device: None,
        }
    }

    #[tokio::test]
    async fn creates_a_complete_project_without_stealing_the_current_workspace() {
        let (dir, state) = state_with_project("agent-project-create").await;
        let before = state.project_root().expect("当前项目");
        let target = dir.path().join("created");
        let control: Arc<dyn ProjectControl> =
            Arc::new(StateProjectControl::new(Arc::downgrade(&state)));
        let tool = ProjectCreateTool::new(control);
        let cancel = hbot_agent::CancellationToken::new();
        let workspace = state.workspace().expect("workspace");
        let output = tool
            .run(
                json!({
                    "path": target.display().to_string(),
                    "name": "Agent 新建项目",
                    "preset": "support-kb"
                }),
                &ctx(workspace, &cancel),
            )
            .await
            .expect("创建项目");
        assert!(!output.is_error, "{}", output.content);

        let value: Value = serde_json::from_str(&output.content).expect("JSON 结果");
        assert_eq!(value["opened"], false);
        assert_eq!(value["entry"], "src/main.ts");
        assert!(
            !value["path"]
                .as_str()
                .expect("path 是字符串")
                .starts_with(r"\\?\"),
            "给用户的路径不应带 Windows canonicalize 前缀：{}",
            value["path"]
        );
        assert!(target.join("hbot.json").is_file());
        assert!(target.join("src/main.ts").is_file());
        assert!(target.join("src/features/support/feature.json").is_file());
        assert!(target.join("bots.json").is_file());
        hbot_code::compile_project(&target).expect("生成的项目必须可编译");

        assert_eq!(
            state.project_root(),
            Some(before),
            "工具不能偷偷切换当前 workspace"
        );
        let stored = state
            .store()
            .get_project_by_path(
                &std::fs::canonicalize(&target)
                    .expect("目标 realpath")
                    .to_string_lossy(),
            )
            .expect("按路径查项目");
        assert!(stored.is_some(), "新项目必须登记进 projects 表");
    }

    #[test]
    fn rejects_relative_paths_before_touching_the_disk() {
        let error = parse_create(&json!({"path": "new-project", "name": "x"}))
            .expect_err("相对路径必须拒绝");
        assert!(error.to_string().contains("绝对路径"), "{error}");
    }

    #[test]
    fn registers_exactly_one_tool() {
        let mut registry = hbot_agent::ToolRegistry::new();
        let control: Arc<dyn ProjectControl> =
            Arc::new(StateProjectControl::new(std::sync::Weak::new()));
        register_tools(&mut registry, control);
        assert_eq!(registry.len(), TOOL_NAMES.len());
        for name in TOOL_NAMES {
            assert!(registry.get(name).is_some(), "{name} 未注册");
        }
    }
}
