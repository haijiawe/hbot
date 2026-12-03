-- 0014_bot_features.sql —— 会话级功能包开关与配置（docs/10-plugin-model.md §5）。
--
-- 为什么是独立表而不是复用 bot_kv：
--   * 功能开关属于**宿主读模型**，UI 要按会话列出全部功能包，SQL 必须能按
--     (bot_id, conversation_id) 一次取全；塞进 KV 只能按前缀扫，还要和业务键抢命名空间。
--   * `feature_id` 是清单里的稳定 id，不是用户可写的任意键；独立表才能加 FK/唯一约束。
--   * 配置是 JSON 对象，存储层不解析（与 bot_kv.value_json 同口径）。
--
-- ## 主键
--
-- `PRIMARY KEY (bot_id, conversation_id, feature_id)` 已经是唯一索引，
-- `list` 走前导列 `(bot_id, conversation_id)`，`set` 按全键 upsert，**不再额外建索引**。
--
-- ## 级联
--
-- bot 删除级联删功能状态；conversation 删除也级联（同一会话的状态没有存在意义）。
-- 与 bot_kv / logs / bot_jobs 同口径，不留孤儿行。
--
-- ## 时间
--
-- `updated_at` 由调用方注入 Unix 毫秒；SQL 里不取当前时间，测试才能注入边界。

CREATE TABLE IF NOT EXISTS bot_features (
    bot_id          TEXT    NOT NULL REFERENCES bots (id) ON DELETE CASCADE,
    conversation_id TEXT    NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    feature_id      TEXT    NOT NULL,
    enabled         INTEGER NOT NULL,
    config_json     TEXT    NOT NULL DEFAULT '{}',
    updated_at      INTEGER NOT NULL,
    PRIMARY KEY (bot_id, conversation_id, feature_id)
);
