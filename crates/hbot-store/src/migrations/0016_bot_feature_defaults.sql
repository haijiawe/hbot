-- 0016_bot_feature_defaults.sql —— Bot 级功能包默认开关与配置（docs/10-plugin-model.md §5）。
--
-- 为什么再建一张表而不是给 bot_features 加 nullable conversation_id：
--   * 会话覆盖的主键必须含 conversation_id，Bot 默认不含；混在一张表里会让
--     UNIQUE / UPSERT 的冲突键变成三态，读侧还要解释 NULL。
--   * 解析顺序固定为「会话覆盖 > Bot 默认 > 清单 defaultEnabled」；两张表各自
--     只表达一层，读侧合并时不需要靠 NULL 猜作用域。
--
-- 级联：bot 删除级联删默认；功能包从清单删掉后的孤儿行由读侧忽略（与
-- bot_features 同口径），存储层不依赖 hbot-code 的清单。
--
-- 时间：updated_at 由调用方注入 Unix 毫秒，SQL 不取当前时间。

CREATE TABLE IF NOT EXISTS bot_feature_defaults (
    bot_id      TEXT    NOT NULL REFERENCES bots (id) ON DELETE CASCADE,
    feature_id  TEXT    NOT NULL,
    enabled     INTEGER NOT NULL,
    config_json TEXT    NOT NULL DEFAULT '{}',
    updated_at  INTEGER NOT NULL,
    PRIMARY KEY (bot_id, feature_id)
);
