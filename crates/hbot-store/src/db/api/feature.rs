use super::super::*;

use crate::{BotFeatureDefaultRow, BotFeatureRow};

impl Store {
    /// 列出一个会话的功能包状态，按 `feature_id` 升序。
    ///
    /// 走 db 线程（与写同序）：UI `set` 完紧接着 `list` 必须看到新值。
    pub fn list_bot_features(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
    ) -> Result<Vec<BotFeatureRow>> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        self.submit(|reply| StoreOp::ListBotFeatures {
            bot_id,
            conversation_id,
            reply,
        })
    }

    /// 写一条功能包状态（upsert；不存在则插入）。
    ///
    /// `config_json` 必须是 JSON 对象的文本；调用方校验，存储层只落库。
    pub fn set_bot_feature(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
        feature_id: &str,
        enabled: bool,
        config_json: &str,
        updated_at: i64,
    ) -> Result<()> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        let feature_id = feature_id.to_owned();
        let config_json = config_json.to_owned();
        self.submit(|reply| StoreOp::SetBotFeature {
            bot_id,
            conversation_id,
            feature_id,
            enabled,
            config_json,
            updated_at,
            reply,
        })
    }

    /// 删除一条会话覆盖；不存在时也成功（幂等）。
    pub fn delete_bot_feature(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
        feature_id: &str,
    ) -> Result<()> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        let feature_id = feature_id.to_owned();
        self.submit(|reply| StoreOp::DeleteBotFeature {
            bot_id,
            conversation_id,
            feature_id,
            reply,
        })
    }

    /// 列出一个 Bot 的功能包默认状态，按 `feature_id` 升序。
    ///
    /// 与 `list_bot_features` 一样走 db 线程：UI 刚 `set` 完紧接着 `list` 必须看到新值。
    pub fn list_bot_feature_defaults(&self, bot_id: &BotId) -> Result<Vec<BotFeatureDefaultRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ListBotFeatureDefaults { bot_id, reply })
    }

    /// 写一条 Bot 级功能包默认（upsert；不存在则插入）。
    pub fn set_bot_feature_default(
        &self,
        bot_id: &BotId,
        feature_id: &str,
        enabled: bool,
        config_json: &str,
        updated_at: i64,
    ) -> Result<()> {
        let bot_id = *bot_id;
        let feature_id = feature_id.to_owned();
        let config_json = config_json.to_owned();
        self.submit(|reply| StoreOp::SetBotFeatureDefault {
            bot_id,
            feature_id,
            enabled,
            config_json,
            updated_at,
            reply,
        })
    }

    /// 删除一条 Bot 级功能包默认；不存在时也成功（幂等）。
    pub fn delete_bot_feature_default(&self, bot_id: &BotId, feature_id: &str) -> Result<()> {
        let bot_id = *bot_id;
        let feature_id = feature_id.to_owned();
        self.submit(|reply| StoreOp::DeleteBotFeatureDefault {
            bot_id,
            feature_id,
            reply,
        })
    }
}
