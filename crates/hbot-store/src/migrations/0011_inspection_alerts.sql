-- 巡检告警状态：确认（ack）与静默（silence）按项目 + Bot 持久化。
-- 只存状态，不存日志内容：告警本身仍由最近日志与运行快照现算。
CREATE TABLE IF NOT EXISTS inspection_alert_states (
    project_id     TEXT    NOT NULL,
    bot_id         TEXT    NOT NULL,
    acked_at       INTEGER,
    silenced_until INTEGER,
    updated_at     INTEGER NOT NULL,
    PRIMARY KEY (project_id, bot_id)
);
