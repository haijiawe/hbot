-- 巡检自动恢复的每次真实尝试；不做“假装恢复”的空行。
CREATE TABLE IF NOT EXISTS inspection_recoveries (
    id           TEXT PRIMARY KEY NOT NULL,
    project_id   TEXT NOT NULL,
    bot_id       TEXT NOT NULL,
    attempted_at INTEGER NOT NULL,
    attempt      INTEGER NOT NULL,
    outcome      TEXT NOT NULL,
    error        TEXT,
    notified     INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_inspection_recoveries_project_bot
    ON inspection_recoveries (project_id, bot_id, attempted_at DESC);
