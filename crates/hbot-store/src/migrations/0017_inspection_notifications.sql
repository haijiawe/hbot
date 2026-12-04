-- 巡检自动恢复的站内通知投递记录：每一次真实投递一行，不复用恢复行的布尔。
-- `state` 由核心按事件总线当时的订阅者数给出：delivered / failed。
CREATE TABLE IF NOT EXISTS inspection_notifications (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT NOT NULL,
    bot_id      TEXT NOT NULL,
    recovery_id TEXT NOT NULL,
    attempted_at INTEGER NOT NULL,
    attempt     INTEGER NOT NULL,
    outcome     TEXT NOT NULL,
    channel     TEXT NOT NULL,
    state       TEXT NOT NULL,
    error       TEXT
);

CREATE INDEX IF NOT EXISTS idx_inspection_notifications_project_at
    ON inspection_notifications (project_id, attempted_at DESC);
