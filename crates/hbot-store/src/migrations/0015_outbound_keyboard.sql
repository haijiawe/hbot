-- 0015_outbound_keyboard.sql —— 出站消息带内嵌键盘（消息按钮）。
--
-- 为什么新开文件而不是改 0010：已发布的迁移永不编辑（docs/05-quality-gates.md §2 G6）。
--
-- keyboard_json 是 hbot_core::MessageKeyboard 的 JSON；NULL = 不带键盘。
-- 键盘必须落库而不是只留在内存：outbound 是“先落库再发、失败重试、跨重启续发”的队列，
-- 只在内存里带键盘会让重试/续发后的消息退化成纯文本，用户点不到按钮。
ALTER TABLE outbound ADD COLUMN keyboard_json TEXT;
