-- 0012_metrics.sql — 本地最小指标集（H-01）。
--
-- 只落四类上线 30 天要看的指标，不建通用分析平台：
--
--   * `first_message_latency_ms`：Bot 启动 → 第一条 outbound 的毫秒数；
--   * `session_crash`：一次 handler 连续失败触发的降级（会话级崩溃计数）；
--   * `agent_repair_attempt` / `agent_repair_success`：自动回灌修复的尝试与成功；
--   * `ai_prompt_tokens` / `ai_completion_tokens` / `ai_calls`：`ctx.ai.complete` 的用量。
--
-- 全部本地保存、不上传；`at` 是写入时刻（Unix 毫秒），统计按窗口过滤。
-- 不存正文：指标只看计数与毫秒，避免把 prompt/回复或密钥带进第二张表。

CREATE TABLE IF NOT EXISTS metrics (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    bot_id  TEXT    REFERENCES bots (id) ON DELETE CASCADE,
    kind    TEXT    NOT NULL,
    value   INTEGER NOT NULL,
    at      INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_metrics_kind_at ON metrics (kind, at);
CREATE INDEX IF NOT EXISTS idx_metrics_bot_at ON metrics (bot_id, at);
