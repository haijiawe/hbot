use hbot_core::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 命令的返回结果。
///
/// **这是唯一错误通道**：`dispatch(command) -> Response`，桌面与后台都不再包
/// `Result<Response, ApiError>`（否则错误有两个来源）。需要拆成传输层形状时用
/// [`Response::into_result`]。
///
/// 用 tagged 枚举而不是 `{ok: bool, data?, error?}`，避免出现"既无 data 也无
/// error"的非法状态。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    /// 成功；`data` 为命令结果（无结果时为 `null`，形状见 [`super`] 的表）。
    Ok {
        /// 命令返回数据。
        #[serde(default)]
        // 任意 JSON：TS 侧用 `unknown` 而非 `any`，调用方必须显式收窄。
        #[ts(type = "unknown | null")]
        data: Option<Value>,
    },

    /// 失败。
    Error {
        /// 错误详情。
        error: ApiError,
    },
}

impl Response {
    /// 成功且没有返回数据。
    pub fn ok() -> Self {
        Self::Ok { data: None }
    }

    /// 成功并携带 JSON 数据。
    pub fn with_data(data: Value) -> Self {
        Self::Ok { data: Some(data) }
    }

    /// 失败。
    pub fn error(error: ApiError) -> Self {
        Self::Error { error }
    }

    /// 拆成 `Result`：传输层（JSON-RPC 的 `result` / `error` 字段、Tauri 的
    /// `Result<T, E>`）需要这个形状。成功但无数据时为 `Ok(None)`。
    pub fn into_result(self) -> Result<Option<Value>, ApiError> {
        match self {
            Self::Ok { data } => Ok(data),
            Self::Error { error } => Err(error),
        }
    }
}

/// 错误对象：`{ code, message, data }`。
///
/// - `code` 来自 [`HbotError::code`]（`-32001..=-32006`），是 UI 判断错误类别的唯一依据；
/// - `message` 可直接展示，不得包含密钥（脱敏规则见 `docs/02-architecture.md` §11.3）；
/// - `data` 是结构化补充信息，字段因错误而异。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct ApiError {
    /// RPC 错误码（`-32001` 资源不存在 … `-32006` 内部错误）。
    pub code: i32,
    /// 可展示的错误信息。
    pub message: String,
    /// 结构化补充信息；没有时序列化为 `null`。
    #[serde(default)]
    // 形状因错误而异（如 `{ entity, id }` / `{ operation, timeoutMs }`），
    // UI 需要按 `code` 收窄，不能用 `any`。
    #[ts(type = "unknown | null")]
    pub data: Option<Value>,
}

impl From<HbotError> for ApiError {
    fn from(error: HbotError) -> Self {
        let data = match &error {
            HbotError::NotFound { entity, id } => Some(serde_json::json!({
                "entity": entity,
                "id": id,
            })),
            HbotError::Timeout {
                operation,
                timeout_ms,
            } => Some(serde_json::json!({
                "operation": operation,
                "timeoutMs": timeout_ms,
            })),
            HbotError::Invalid { .. }
            | HbotError::Conflict { .. }
            | HbotError::Denied { .. }
            | HbotError::Internal { .. } => None,
        };

        Self {
            code: error.code(),
            message: error.to_string(),
            data,
        }
    }
}
