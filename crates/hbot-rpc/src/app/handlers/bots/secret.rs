//! 每 Bot 模型密钥与连通性命令（`bot_secret_set` / `bot_secret_status` / `bot_model_test`）。

use std::sync::Arc;

use hbot_agent::provider::NullSink;
use hbot_agent::{CancellationToken, ChatMessage, CompletionRequest};
use hbot_core::{BotId, HbotError, redact_text};

use crate::app::AppState;
use crate::app::agent::default_provider_factory;
use crate::app::ai::{profile_of, resolve_route};
use crate::app::handlers::{failed, ok_data};
use crate::app::runtime::bots_doc;
use crate::app::services::bot_secret;
use crate::dto::{BotModelTestView, Response};

/// 探针 prompt：固定短句，不让人设/知识污染“是否连通”的判断。
const PROBE_PROMPT: &str = "只回复两个字：OK。不要解释。";
/// 探针预算比 UI 试聊短；连不上要尽快报。
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// 写或清除一个 Bot 的 key。空串清除；返回 `present` / `storage`，不回显正文。
pub async fn secret_set(state: &AppState, bot_id: BotId, api_key: String) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid("没有打开项目：Bot 密钥需要项目根"));
    };
    let doc = match state
        .blocking({
            let root = root.clone();
            move || bots_doc::read_doc(&root)
        })
        .await
    {
        Ok(doc) => doc,
        Err(error) => return failed(error),
    };
    if !bots_doc::contains(&doc, bot_id) {
        return failed(HbotError::not_found("bot", bot_id.to_string()));
    }
    let data_dir = state.data_dir().to_path_buf();
    match state
        .blocking(move || bot_secret::set(&data_dir, &root, bot_id, &api_key))
        .await
    {
        Ok(status) => ok_data(&status),
        Err(error) => failed(error),
    }
}

/// 读 key 状态；文件损坏报 `storage: "corrupt"`，不冒充“没有 key”。
pub async fn secret_status(state: &AppState, bot_id: BotId) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid("没有打开项目：Bot 密钥需要项目根"));
    };
    let data_dir = state.data_dir().to_path_buf();
    match state
        .blocking(move || Ok::<_, HbotError>(bot_secret::status(&data_dir, &root, bot_id)))
        .await
    {
        Ok(status) => ok_data(&status),
        Err(error) => failed(error),
    }
}

/// 用这个 Bot 当前路由发一次最小补全；返回真实模型 / 来源 / 耗时。
pub async fn model_test(state: &Arc<AppState>, bot_id: BotId) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid("没有打开项目：Bot 模型探针需要项目根"));
    };
    let data_dir = state.data_dir().to_path_buf();
    let profile = profile_of(&root, bot_id);
    let route = match state
        .blocking(move || resolve_route(&data_dir, &root, Some(bot_id), profile.as_ref()))
        .await
    {
        Ok(Some(route)) => route,
        Ok(None) => {
            return failed(HbotError::invalid(
                "没有可用的模型配置：请先配置项目 agent.json，或给这个 Bot 填端点 + API key",
            ));
        }
        Err(error) => return failed(error),
    };
    let provider = match default_provider_factory(&route.config) {
        Ok(provider) => provider,
        Err(error) => return failed(error),
    };
    let model = route.config.model().to_owned();
    let source = route.source.as_str().to_owned();
    let cancel = CancellationToken::new();
    let request = CompletionRequest {
        model: model.clone(),
        messages: vec![ChatMessage::user(PROBE_PROMPT)],
        tools: Vec::new(),
        temperature: Some(0.0),
        max_tokens: Some(64),
        cancel: cancel.clone(),
    };
    let started = std::time::Instant::now();
    let mut sink = NullSink;
    let completion =
        match tokio::time::timeout(PROBE_TIMEOUT, provider.complete(request, &mut sink)).await {
            Ok(Ok(completion)) => completion,
            Ok(Err(error)) => {
                return failed(HbotError::internal(format!(
                    "模型探针失败：{}",
                    redact_text(&error.to_string())
                )));
            }
            Err(_) => {
                cancel.cancel();
                return failed(HbotError::internal("模型探针超时：30 秒内没有返回"));
            }
        };
    let text = completion.text().trim();
    if text.is_empty() {
        return failed(HbotError::internal("模型探针返回了空回复"));
    }
    let reply: String = text.chars().take(200).collect();
    ok_data(&BotModelTestView {
        model,
        source,
        latency_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
        reply,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_prompt_is_fixed_and_short() {
        assert!(PROBE_PROMPT.chars().count() < 40);
        assert!(!PROBE_PROMPT.contains("{{"));
    }
}
