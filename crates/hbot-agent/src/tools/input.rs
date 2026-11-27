//! `operate_screen`：让 Agent 在**已授权的目标应用**里点击、输入、按组合键。
//!
//! 这不是"全局键鼠宏"：每次调用都必须带 `app`（进程名），设备闸会核对
//! 当前生效会话的白名单；没有目标进程的输入一律拒绝。窗口枚举仍不对 Agent 开放。
//!
//! 视觉限制也要说清楚：`read_screen` 目前只返回 OCR 文本，没有坐标框；
//! 所以这个工具能"动手"，但"看懂画面"仍要靠模型/用户给出坐标或规则。

use std::time::Duration;

use async_trait::async_trait;
use hbot_core::{DeviceCapability, DeviceError, HbotError, InputAction, MouseButton};
use serde_json::{Value, json};

use super::{Risk, Tool, ToolCtx, ToolOutput, blocking, required_str};

/// 一次最多注入多少字符。
pub const MAX_TEXT_CHARS: usize = 4_096;
/// 组合键最多几个键。
pub const MAX_KEYS: usize = 8;
/// 坐标绝对值上限（物理像素；多屏可以为负）。
pub const MAX_COORD: i64 = 100_000;

/// 没有装配设备后端时的解释。
pub const INPUT_UNAVAILABLE: &str = "没有装配设备后端（本机未启用设备能力，或平台不支持）";

/// 在目标应用里执行一次输入动作。
#[derive(Clone, Copy, Debug, Default)]
pub struct OperateScreenTool;

#[async_trait]
impl Tool for OperateScreenTool {
    fn name(&self) -> &str {
        "operate_screen"
    }

    fn description(&self) -> &str {
        "在已授权的目标应用窗口里操作鼠标键盘：点击、移动、按下/抬起鼠标键、滚轮、\
         输入文字、按组合键、按下/抬起单键。必须提供 app（进程名，如 game.exe）；\
         没有设备会话授权、或 app 不在白名单时会被拒绝。每次调用都需要审批。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "app": {
                    "type": "string",
                    "description": "目标进程名，如 game.exe；只填进程名，不填路径"
                },
                "action": {
                    "type": "string",
                    "enum": [
                        "click", "move", "mouse_down", "mouse_up", "scroll",
                        "type", "key_combo", "key_down", "key_up"
                    ],
                    "description": "见各动作说明"
                },
                "x": {
                    "type": "integer",
                    "minimum": -MAX_COORD,
                    "maximum": MAX_COORD,
                    "description": "click/move 的绝对 X（物理像素）"
                },
                "y": {
                    "type": "integer",
                    "minimum": -MAX_COORD,
                    "maximum": MAX_COORD,
                    "description": "click/move 的绝对 Y（物理像素）"
                },
                "button": {
                    "type": "string",
                    "enum": ["left", "right", "middle"],
                    "description": "click/mouse_down/mouse_up 的鼠标键，默认 left"
                },
                "notches": {
                    "type": "integer",
                    "minimum": -20,
                    "maximum": 20,
                    "description": "scroll 的格数，正数向上、负数向下"
                },
                "text": {
                    "type": "string",
                    "description": "type 要输入的文字，最多 4096 字符"
                },
                "keys": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "key_combo 的键名数组，如 [\"ctrl\", \"c\"]，最多 8 个"
                },
                "key": {
                    "type": "string",
                    "description": "key_down/key_up 的单键名，如 w、space、shift"
                }
            },
            "required": ["app", "action"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        // 这是会改外部状态的键鼠动作，不能按只读处理。
        Risk::Command
    }

    fn required_capabilities(&self) -> &'static [DeviceCapability] {
        &[DeviceCapability::Input]
    }

    fn timeout(&self) -> Duration {
        Duration::from_secs(10)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        let app = parse_app(required_str(self.name(), &args, "app")?)?;
        let action = parse_action(&args)?;
        let action_label = action_label(&action);

        let backend = ctx
            .device
            .clone()
            .ok_or_else(|| HbotError::denied(INPUT_UNAVAILABLE))?;

        let app_for_call = app.clone();
        blocking(move || {
            // 目标进程是必填的：DeviceBackend::input 的第二个参数是白名单，
            // 装饰器会要求这里恰好一个进程，并核对 live 会话。
            backend
                .input(&action, std::slice::from_ref(&app_for_call))
                .map_err(input_error)
        })
        .await?;

        Ok(ToolOutput::text(format!(
            "已执行 {action_label}，目标进程：{app}"
        )))
    }
}

fn parse_app(raw: &str) -> Result<String, HbotError> {
    let app = raw.trim();
    if app.is_empty() {
        return Err(HbotError::invalid("app 不能为空"));
    }
    if app.contains('/') || app.contains('\\') {
        return Err(HbotError::invalid(
            "app 只填进程名（如 game.exe），不要填路径",
        ));
    }
    if app.chars().count() > 260 {
        return Err(HbotError::invalid("app 太长"));
    }
    Ok(app.to_owned())
}

fn parse_action(args: &Value) -> Result<InputAction, HbotError> {
    match required_str("operate_screen", args, "action")? {
        "click" => {
            let x = required_i32(args, "x")?;
            let y = required_i32(args, "y")?;
            Ok(InputAction::Click {
                x,
                y,
                button: parse_button(args)?,
            })
        }
        "move" => {
            let x = required_i32(args, "x")?;
            let y = required_i32(args, "y")?;
            Ok(InputAction::Move { x, y })
        }
        "mouse_down" => Ok(InputAction::MouseDown {
            button: parse_button(args)?,
        }),
        "mouse_up" => Ok(InputAction::MouseUp {
            button: parse_button(args)?,
        }),
        "scroll" => {
            let notches = args
                .get("notches")
                .and_then(Value::as_i64)
                .ok_or_else(|| HbotError::invalid("scroll 需要整数 notches"))?;
            if notches == 0 || !(-20..=20).contains(&notches) {
                return Err(HbotError::invalid("notches 必须在 -20..=-1 或 1..=20 之间"));
            }
            Ok(InputAction::Scroll {
                notches: i32::try_from(notches)
                    .map_err(|_| HbotError::invalid("notches 超出 i32 范围"))?,
            })
        }
        "type" => {
            let text = required_str("operate_screen", args, "text")?;
            if text.is_empty() {
                return Err(HbotError::invalid("text 不能为空"));
            }
            if text.chars().count() > MAX_TEXT_CHARS {
                return Err(HbotError::invalid(format!(
                    "text 超过 {MAX_TEXT_CHARS} 字符上限"
                )));
            }
            Ok(InputAction::Text {
                text: text.to_owned(),
            })
        }
        "key_combo" => {
            let keys = args
                .get("keys")
                .and_then(Value::as_array)
                .ok_or_else(|| HbotError::invalid("key_combo 需要 keys 数组"))?;
            if keys.is_empty() || keys.len() > MAX_KEYS {
                return Err(HbotError::invalid(format!(
                    "keys 数量必须在 1..={MAX_KEYS} 之间"
                )));
            }
            let mut parsed = Vec::with_capacity(keys.len());
            for key in keys {
                let key = key
                    .as_str()
                    .ok_or_else(|| HbotError::invalid("keys 的每一项都必须是字符串"))?
                    .trim();
                if key.is_empty() || key.chars().count() > 32 {
                    return Err(HbotError::invalid("每个键名必须是非空且不超过 32 字符"));
                }
                parsed.push(key.to_owned());
            }
            Ok(InputAction::Combo { keys: parsed })
        }
        "key_down" => Ok(InputAction::KeyDown {
            key: parse_single_key(args)?,
        }),
        "key_up" => Ok(InputAction::KeyUp {
            key: parse_single_key(args)?,
        }),
        other => Err(HbotError::invalid(format!(
            "action 必须是 click、move、mouse_down、mouse_up、scroll、type、key_combo、key_down、key_up 之一，收到 {other}"
        ))),
    }
}

fn parse_button(args: &Value) -> Result<MouseButton, HbotError> {
    match args.get("button").and_then(Value::as_str) {
        None | Some("left") => Ok(MouseButton::Left),
        Some("right") => Ok(MouseButton::Right),
        Some("middle") => Ok(MouseButton::Middle),
        Some(other) => Err(HbotError::invalid(format!(
            "button 必须是 left、right、middle 之一，收到 {other}"
        ))),
    }
}

fn parse_single_key(args: &Value) -> Result<String, HbotError> {
    let key = required_str("operate_screen", args, "key")?.trim();
    if key.is_empty() || key.chars().count() > 32 {
        return Err(HbotError::invalid("key 必须是非空且不超过 32 字符"));
    }
    Ok(key.to_owned())
}

fn required_i32(args: &Value, key: &str) -> Result<i32, HbotError> {
    let number = args
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| HbotError::invalid(format!("{key} 必须是整数")))?;
    if !(-MAX_COORD..=MAX_COORD).contains(&number) {
        return Err(HbotError::invalid(format!(
            "{key} 必须在 -{MAX_COORD}..={MAX_COORD} 之间"
        )));
    }
    i32::try_from(number).map_err(|_| HbotError::invalid(format!("{key} 超出 i32 范围")))
}

fn action_label(action: &InputAction) -> &'static str {
    match action {
        InputAction::Click { .. } => "click",
        InputAction::Text { .. } => "type",
        InputAction::Combo { .. } => "key_combo",
        InputAction::Move { .. } => "move",
        InputAction::MouseDown { .. } => "mouse_down",
        InputAction::MouseUp { .. } => "mouse_up",
        InputAction::Scroll { .. } => "scroll",
        InputAction::KeyDown { .. } => "key_down",
        InputAction::KeyUp { .. } => "key_up",
    }
}

fn input_error(error: DeviceError) -> HbotError {
    match error {
        DeviceError::AppNotAllowed { .. }
        | DeviceError::NotGranted { .. }
        | DeviceError::NotEnabled { .. }
        | DeviceError::NotDeclared { .. }
        | DeviceError::Expired
        | DeviceError::Revoked => HbotError::denied(format!("{}: {error}", error.code())),
        other => HbotError::internal(format!("{}: {other}", other.code())),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use hbot_core::{
        ClipboardOp, ClipboardValue, DeviceBackend, DeviceCapabilityReport, OcrRequest, OcrText,
        SandboxMode, Screenshot, ScreenshotRequest, WindowInfo,
    };
    use serde_json::json;

    use super::*;
    use crate::cancel::CancellationToken;
    use crate::test_support::{TestDir, session_id};

    #[derive(Default)]
    struct FakeInputBackend {
        calls: AtomicUsize,
        seen: Mutex<Vec<(InputAction, Vec<String>)>>,
    }

    impl DeviceBackend for FakeInputBackend {
        fn capabilities(&self) -> DeviceCapabilityReport {
            DeviceCapabilityReport {
                input: true,
                ..DeviceCapabilityReport::default()
            }
        }

        fn screenshot(&self, _request: &ScreenshotRequest) -> Result<Screenshot, DeviceError> {
            Err(DeviceError::HostLimit {
                detail: "测试后端不截屏".to_owned(),
            })
        }

        fn ocr(&self, _request: &OcrRequest) -> Result<OcrText, DeviceError> {
            Err(DeviceError::HostLimit {
                detail: "测试后端不 OCR".to_owned(),
            })
        }

        fn input(&self, action: &InputAction, apps: &[String]) -> Result<(), DeviceError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen
                .lock()
                .expect("锁")
                .push((action.clone(), apps.to_vec()));
            Ok(())
        }

        fn windows(&self) -> Result<Vec<WindowInfo>, DeviceError> {
            Err(DeviceError::HostLimit {
                detail: "测试后端不枚举".to_owned(),
            })
        }

        fn clipboard(&self, _op: &ClipboardOp) -> Result<ClipboardValue, DeviceError> {
            Err(DeviceError::HostLimit {
                detail: "测试后端不读剪贴板".to_owned(),
            })
        }
    }

    fn ctx<'a>(
        dir: &'a TestDir,
        cancel: &'a CancellationToken,
        device: Option<Arc<dyn DeviceBackend>>,
    ) -> ToolCtx<'a> {
        ToolCtx {
            workspace: dir.workspace(),
            sandbox: SandboxMode::WorkspaceWrite,
            cancel,
            session_id: session_id(),
            call_id: "call",
            edits: None,
            command: None,
            device,
        }
    }

    #[tokio::test]
    async fn clicks_in_the_named_app() {
        let dir = TestDir::new("operate_click");
        let cancel = CancellationToken::new();
        let backend = Arc::new(FakeInputBackend::default());
        let output = OperateScreenTool
            .run(
                json!({"app":"game.exe","action":"click","x":10,"y":20,"button":"right"}),
                &ctx(&dir, &cancel, Some(backend.clone())),
            )
            .await
            .expect("应能点击");
        assert!(!output.is_error);
        assert!(output.content.contains("click"));
        let seen = backend.seen.lock().expect("锁");
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].1, vec!["game.exe".to_owned()]);
        assert!(matches!(
            seen[0].0,
            InputAction::Click {
                x: 10,
                y: 20,
                button: MouseButton::Right
            }
        ));
    }

    #[tokio::test]
    async fn types_text_and_combo() {
        let dir = TestDir::new("operate_type");
        let cancel = CancellationToken::new();
        let backend = Arc::new(FakeInputBackend::default());
        OperateScreenTool
            .run(
                json!({"app":"game.exe","action":"type","text":"hello"}),
                &ctx(&dir, &cancel, Some(backend.clone())),
            )
            .await
            .expect("应能输入");
        OperateScreenTool
            .run(
                json!({"app":"game.exe","action":"key_combo","keys":["ctrl","c"]}),
                &ctx(&dir, &cancel, Some(backend.clone())),
            )
            .await
            .expect("应能按组合键");
        let seen = backend.seen.lock().expect("锁");
        assert_eq!(seen.len(), 2);
        assert!(matches!(
            &seen[0].0,
            InputAction::Text { text } if text == "hello"
        ));
        assert!(matches!(
            &seen[1].0,
            InputAction::Combo { keys } if keys == &vec!["ctrl".to_owned(), "c".to_owned()]
        ));
    }

    #[tokio::test]
    async fn moves_scrolls_and_holds_keys() {
        let dir = TestDir::new("operate_more");
        let cancel = CancellationToken::new();
        let backend = Arc::new(FakeInputBackend::default());
        for args in [
            json!({"app":"game.exe","action":"move","x":30,"y":40}),
            json!({"app":"game.exe","action":"mouse_down","button":"right"}),
            json!({"app":"game.exe","action":"mouse_up","button":"right"}),
            json!({"app":"game.exe","action":"scroll","notches":3}),
            json!({"app":"game.exe","action":"key_down","key":"w"}),
            json!({"app":"game.exe","action":"key_up","key":"shift"}),
        ] {
            OperateScreenTool
                .run(args, &ctx(&dir, &cancel, Some(backend.clone())))
                .await
                .expect("应能执行");
        }
        let seen = backend.seen.lock().expect("锁");
        assert_eq!(seen.len(), 6);
        assert!(matches!(seen[0].0, InputAction::Move { x: 30, y: 40 }));
        assert!(matches!(
            seen[1].0,
            InputAction::MouseDown {
                button: MouseButton::Right
            }
        ));
        assert!(matches!(
            seen[2].0,
            InputAction::MouseUp {
                button: MouseButton::Right
            }
        ));
        assert!(matches!(seen[3].0, InputAction::Scroll { notches: 3 }));
        assert!(matches!(&seen[4].0, InputAction::KeyDown { key } if key == "w"));
        assert!(matches!(&seen[5].0, InputAction::KeyUp { key } if key == "shift"));
    }

    #[tokio::test]
    async fn missing_backend_is_an_honest_denial() {
        let dir = TestDir::new("operate_none");
        let cancel = CancellationToken::new();
        let error = OperateScreenTool
            .run(
                json!({"app":"game.exe","action":"click","x":1,"y":2}),
                &ctx(&dir, &cancel, None),
            )
            .await
            .expect_err("没装后端必须拒绝");
        assert!(error.to_string().contains("没有装配设备后端"));
    }

    #[tokio::test]
    async fn paths_and_bad_shapes_are_refused() {
        let dir = TestDir::new("operate_bad");
        let cancel = CancellationToken::new();
        let backend: Arc<dyn DeviceBackend> = Arc::new(FakeInputBackend::default());
        for args in [
            json!({"app":"C:\\\\game.exe","action":"click","x":1,"y":2}),
            json!({"app":"game.exe","action":"click","x":1}),
            json!({"app":"game.exe","action":"move","x":1}),
            json!({"app":"game.exe","action":"scroll","notches":0}),
            json!({"app":"game.exe","action":"key_down","key":""}),
            json!({"app":"game.exe","action":"key_combo","keys":[]}),
            json!({"app":"game.exe","action":"type","text":""}),
            json!({"app":"game.exe","action":"nope"}),
            json!({"app":"game.exe","action":"type","text":"x".repeat(MAX_TEXT_CHARS + 1)}),
        ] {
            let error = OperateScreenTool
                .run(args, &ctx(&dir, &cancel, Some(backend.clone())))
                .await
                .expect_err("非法参数必须拒绝");
            assert!(
                matches!(error, HbotError::Invalid { .. }),
                "期望 Invalid，实际：{error}"
            );
        }
    }

    #[test]
    fn declares_input_capability_and_command_risk() {
        assert_eq!(
            OperateScreenTool.required_capabilities(),
            &[DeviceCapability::Input]
        );
        assert_eq!(OperateScreenTool.risk(), Risk::Command);
    }
}
