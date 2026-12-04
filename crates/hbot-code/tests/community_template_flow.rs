//! 社群模板的端到端流程：真的脚手架、真编译、真 isolate。
//!
//! 只替换宿主端口（KV），因为那是调用方不该复现的部分：
//! ① 普通闲聊默认沉默；② `/规则`、`/帮助` 能回答；
//! ③ `/签到` 只成功一次，`/我的` 读得到积分；
//! ④ 风控词会提醒并记录，十分钟内不重复提醒；
//! ⑤ 同一会话同一发送者每分钟第 6 条触发刷屏提醒。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hbot_code::{
    FeatureRegistry, FeatureState, HttpConfig, Limits, Sandbox, compile_project, route_command,
    scaffold_template,
};
use hbot_core::{
    BotId, BotState, BotStateError, ConversationId, HistoryDirection, HistoryEntry, HistoryReader,
    KvEntry, KvWriteOptions, Timestamp,
};
use serde_json::{Value, json};

const BOT: &str = "00000000-0000-0000-0000-000000000001";
const HISTORY_CONVERSATION: &str = "00000000-0000-0000-0000-0000000000aa";

struct Project(PathBuf);

impl Project {
    fn community() -> Self {
        let root = std::env::temp_dir().join(format!(
            "hbot-community-template-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        scaffold_template(&root, "demo", "community").expect("community 模板应能脚手架");
        Self(root)
    }

    fn preset(id: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "hbot-preset-{id}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        hbot_code::scaffold_preset(&root, "demo", id)
            .unwrap_or_else(|error| panic!("preset {id} 应能脚手架：{error}"));
        Self(root)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct MemoryState {
    kv: Mutex<HashMap<String, Value>>,
}

impl BotState for MemoryState {
    fn kv_get(&self, _bot_id: &BotId, key: &str) -> Result<Option<Value>, BotStateError> {
        Ok(self.kv.lock().expect("kv").get(key).cloned())
    }

    fn kv_set(
        &self,
        _bot_id: &BotId,
        key: &str,
        value: Value,
        _options: KvWriteOptions,
    ) -> Result<(), BotStateError> {
        self.kv.lock().expect("kv").insert(key.to_owned(), value);
        Ok(())
    }

    fn kv_delete(&self, _bot_id: &BotId, key: &str) -> Result<bool, BotStateError> {
        Ok(self.kv.lock().expect("kv").remove(key).is_some())
    }

    fn kv_list(&self, _bot_id: &BotId, prefix: Option<&str>) -> Result<Vec<String>, BotStateError> {
        let kv = self.kv.lock().expect("kv");
        let mut keys: Vec<String> = kv
            .keys()
            .filter(|key| prefix.is_none_or(|prefix| key.starts_with(prefix)))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    fn kv_set_many(
        &self,
        _bot_id: &BotId,
        entries: Vec<KvEntry>,
        _options: KvWriteOptions,
    ) -> Result<(), BotStateError> {
        let mut kv = self.kv.lock().expect("kv");
        for entry in entries {
            kv.insert(entry.key, entry.value);
        }
        Ok(())
    }
}

impl HistoryReader for MemoryState {
    fn history(
        &self,
        _bot_id: &BotId,
        conversation_id: &ConversationId,
        _limit: u32,
    ) -> Result<Vec<HistoryEntry>, BotStateError> {
        if conversation_id.to_string() != HISTORY_CONVERSATION {
            return Ok(Vec::new());
        }
        Ok(vec![
            HistoryEntry {
                direction: HistoryDirection::Inbound,
                message_id: "h-1".to_owned(),
                external_id: "e-1".to_owned(),
                sender_id: "u1".to_owned(),
                text: "火锅 火锅 烧烤".to_owned(),
                at: Timestamp::from_unix_millis(1),
            },
            HistoryEntry {
                direction: HistoryDirection::Inbound,
                message_id: "h-2".to_owned(),
                external_id: "e-2".to_owned(),
                sender_id: "u1".to_owned(),
                text: "火锅 真好吃".to_owned(),
                at: Timestamp::from_unix_millis(2),
            },
            HistoryEntry {
                direction: HistoryDirection::Inbound,
                message_id: "h-3".to_owned(),
                external_id: "e-3".to_owned(),
                sender_id: "u2".to_owned(),
                text: "今天 吃 火锅".to_owned(),
                at: Timestamp::from_unix_millis(3),
            },
            HistoryEntry {
                direction: HistoryDirection::Outbound,
                message_id: "h-4".to_owned(),
                external_id: "e-4".to_owned(),
                sender_id: "bot".to_owned(),
                text: "回复".to_owned(),
                at: Timestamp::from_unix_millis(4),
            },
        ])
    }
}

fn all_enabled(registry: &FeatureRegistry) -> Vec<FeatureState> {
    registry
        .features()
        .iter()
        .map(|manifest| {
            let config = if manifest.id == "keyword" {
                json!({ "replies": [{ "match": "开门", "reply": "门开了" }] })
            } else if manifest.id == "thesaurus" {
                json!({ "entries": [{ "match": "暗号", "replies": ["收到，暗号正确"] }] })
            } else if manifest.id == "guard" {
                json!({ "words": ["加微信", "内鬼"] })
            } else {
                json!({})
            };
            manifest.state(true, config)
        })
        .collect()
}

fn dispatch(
    sandbox: &Sandbox,
    features: &[FeatureState],
    conversation: &str,
    sender: &str,
    text: &str,
) -> Vec<String> {
    dispatch_kind(sandbox, features, conversation, sender, "group", text)
}

fn dispatch_kind(
    sandbox: &Sandbox,
    features: &[FeatureState],
    conversation: &str,
    sender: &str,
    kind: &str,
    text: &str,
) -> Vec<String> {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let mut event = json!({
        "botId": BOT,
        "conversationId": conversation,
        "senderId": sender,
        "messageId": format!("m-{id}"),
        "externalId": format!("e-{id}"),
        "kind": kind,
        "conversationExternalId": conversation,
        "receivedAt": 1_700_000_000_000_i64 + i64::try_from(id).unwrap_or(0),
        "text": text,
        "raw": {},
        "features": features,
    });
    if let Some(command) = route_command(text, features) {
        event["command"] = json!({
            "featureId": command.feature_id,
            "name": command.name,
            "args": command.args,
            "raw": command.raw,
        });
    }
    let outcome = sandbox
        .dispatch(&event)
        .unwrap_or_else(|error| panic!("事件 `{text}` 应成功：{error}"));
    outcome.replies
}

fn payload(replies: &[String], prefix: &str) -> String {
    replies
        .iter()
        .find_map(|reply| reply.strip_prefix(prefix).map(str::to_owned))
        .unwrap_or_else(|| panic!("缺少以 `{prefix}` 开头的回复，实际：{replies:?}"))
}

#[test]
fn community_template_silence_rules_checkin_and_moderation() {
    let project = Project::community();
    let compiled = compile_project(&project.0).expect("community 模板应编译");
    let features = all_enabled(compiled.features());
    assert_eq!(features.len(), 88, "community 模板应带八十八个功能包");
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");

    let state = Arc::new(MemoryState::default());
    let backend: Arc<dyn BotState> = state.clone();
    let reader: Arc<dyn HistoryReader> = state.clone();
    sandbox.set_state(backend, reader);

    let silent = dispatch(&sandbox, &features, "conv-a", "u1", "大家好");
    assert!(silent.is_empty(), "普通闲聊应默认沉默，实际：{silent:?}");

    let galgame = dispatch(
        &sandbox,
        &features,
        "conv-a",
        "u1",
        "/galgame 近月少女的礼仪",
    );
    assert!(
        galgame.iter().any(|reply| reply.contains("未配置月幕凭据")),
        "ymgal 缺 OAuth 配置时应给出配置提示，实际：{galgame:?}"
    );

    let kokomi = dispatch(&sandbox, &features, "conv-a", "u1", "/kokomi abc");
    assert!(
        kokomi.iter().any(|reply| reply.contains("用法：/kokomi")),
        "kokomi 非法 UID 应在发请求前给出用法，实际：{kokomi:?}"
    );

    let keyword = dispatch(&sandbox, &features, "conv-a", "u1", "帮我开门");
    assert!(
        keyword.iter().any(|reply| reply.contains("门开了")),
        "关键词应自动回复，实际：{keyword:?}"
    );

    let thesaurus = dispatch(&sandbox, &features, "conv-a", "u1", "对个暗号");
    assert!(
        thesaurus.iter().any(|reply| reply == "收到，暗号正确"),
        "多回复词库应命中普通消息，实际：{thesaurus:?}"
    );

    let rules = dispatch(&sandbox, &features, "conv-a", "u1", "/规则");
    assert!(
        rules.iter().any(|reply| reply.contains("群规")),
        "/规则 应回群规，实际：{rules:?}"
    );

    let checkin = dispatch(&sandbox, &features, "conv-a", "u1", "/签到");
    assert!(
        checkin.iter().any(|reply| reply.contains("签到成功")),
        "首次签到应成功，实际：{checkin:?}"
    );
    assert!(
        checkin.iter().any(|reply| reply.contains("连续签到 1 天")),
        "首次签到应记录连续 1 天，实际：{checkin:?}"
    );
    let again = dispatch(&sandbox, &features, "conv-a", "u1", "/签到");
    assert!(
        again.iter().any(|reply| reply.contains("已经签到")),
        "同一天重复签到应被拒绝，实际：{again:?}"
    );
    let me = dispatch(&sandbox, &features, "conv-a", "u1", "/我的");
    assert!(
        me.iter().any(|reply| reply.contains("积分：3")),
        "/我的 应读回 3 分，实际：{me:?}"
    );
    assert!(
        me.iter().any(|reply| reply.contains("连续签到：1 天")),
        "/我的 应显示连续签到天数，实际：{me:?}"
    );

    let rank = dispatch(&sandbox, &features, "conv-a", "u1", "/排行榜");
    assert!(
        rank.iter().any(|reply| reply.contains("u1：3 分")),
        "/排行榜 应读到签到积分，实际：{rank:?}"
    );

    let dice = dispatch(&sandbox, &features, "conv-a", "u1", "/roll 2d6");
    assert!(
        dice.iter().any(|reply| reply.contains("2d6 =")),
        "/roll 应返回骰子结果，实际：{dice:?}"
    );

    let draw = dispatch(&sandbox, &features, "conv-a", "u1", "/十连");
    assert!(
        draw.iter()
            .any(|reply| reply.contains("十连结果") && reply.contains("最高稀有度")),
        "/十连 应返回十连结果与最高稀有度，实际：{draw:?}"
    );

    let keywords = dispatch(&sandbox, &features, "conv-a", "u1", "/关键词");
    assert!(
        keywords.iter().any(|reply| reply.contains("「开门」")),
        "/关键词 应列出本会话规则，实际：{keywords:?}"
    );

    let tarot = dispatch(&sandbox, &features, "conv-a", "u1", "/塔罗");
    assert!(
        tarot
            .iter()
            .any(|reply| reply.contains("·正位") || reply.contains("·逆位")),
        "/塔罗 应返回一张正位/逆位牌，实际：{tarot:?}"
    );
    let tarot_meaning = dispatch(&sandbox, &features, "conv-a", "u1", "/解塔罗 愚者");
    assert!(
        tarot_meaning
            .iter()
            .any(|reply| reply.contains("正位：") && reply.contains("逆位：")),
        "/解塔罗 应返回牌义，实际：{tarot_meaning:?}"
    );

    let poker = dispatch(&sandbox, &features, "conv-a", "u1", "/poker 3");
    assert!(
        poker.iter().any(|reply| reply.contains("抽到：")),
        "/poker 应发牌，实际：{poker:?}"
    );

    let wordle = dispatch(&sandbox, &features, "conv-a", "u1", "/猜单词");
    assert!(
        wordle.iter().any(|reply| reply.contains("猜单词开始")),
        "/猜单词 应开局，实际：{wordle:?}"
    );
    let wordle_guess = dispatch(&sandbox, &features, "conv-a", "u1", "/猜词 crane");
    assert!(
        wordle_guess.iter().any(|reply| {
            reply.contains("还剩") || reply.contains("猜中了") || reply.contains("次数用完了")
        }),
        "/猜词 应返回反馈，实际：{wordle_guess:?}"
    );

    let chatcount = dispatch(&sandbox, &features, HISTORY_CONVERSATION, "u1", "/发言统计");
    assert!(
        chatcount.iter().any(|reply| {
            reply.contains("u1：2 条")
                && reply.contains("u2：1 条")
                && reply.contains("2 位用户")
                && reply.contains("活跃跨度")
        }),
        "/发言统计 应统计最近 50 条用户消息与活跃跨度，实际：{chatcount:?}"
    );

    let hot = dispatch(&sandbox, &features, HISTORY_CONVERSATION, "u1", "/热词");
    assert!(
        hot.iter().any(|reply| reply.contains("火锅：4 次")),
        "/热词 应统计最近消息里的重复词，实际：{hot:?}"
    );

    let joke = dispatch(&sandbox, &features, "conv-a", "u1", "/笑话");
    assert!(
        joke.iter().any(|reply| reply.contains("。")),
        "/笑话 应返回一条笑话，实际：{joke:?}"
    );

    let omikuji = dispatch(&sandbox, &features, "conv-a", "u1", "/求签");
    assert!(
        omikuji
            .iter()
            .any(|reply| reply.contains("签 ·") && reply.contains("仅供娱乐")),
        "/求签 应返回本地签文，实际：{omikuji:?}"
    );

    let chrev = dispatch(&sandbox, &features, "conv-a", "u1", "/反转 你好");
    assert!(
        chrev.iter().any(|reply| reply == "好你"),
        "/反转 应倒序输出文字，实际：{chrev:?}"
    );

    let dish = dispatch(&sandbox, &features, "conv-a", "u1", "/菜谱 番茄炒蛋");
    assert!(
        dish.iter()
            .any(|reply| reply.contains("番茄炒蛋") && reply.contains("食材：")),
        "/菜谱 应返回菜谱步骤，实际：{dish:?}"
    );

    let reborn = dispatch(&sandbox, &features, "conv-a", "u1", "/投胎");
    assert!(
        reborn.iter().any(|reply| reply.contains("投胎结果")),
        "/投胎 应返回随机结果，实际：{reborn:?}"
    );

    let cpstory = dispatch(&sandbox, &features, "conv-a", "u1", "/cp 小明 小红");
    assert!(
        cpstory.iter().any(|reply| reply.contains("CP 短打")
            && reply.contains("小明")
            && reply.contains("小红")),
        "/cp 应生成一段双人短打，实际：{cpstory:?}"
    );

    let abstract_reply = dispatch(&sandbox, &features, "conv-a", "u1", "/抽象话 今天上班好累");
    assert!(
        abstract_reply.iter().any(|reply| reply.contains("搬砖")),
        "/抽象话 应替换常见词，实际：{abstract_reply:?}"
    );

    let kfc = dispatch(&sandbox, &features, "conv-a", "u1", "/疯狂星期四");
    assert!(
        kfc.iter()
            .any(|reply| reply.contains("玩梗，不收钱") && reply.contains("疯狂星期四")),
        "/疯狂星期四 应返回带免责声明的文案，实际：{kfc:?}"
    );

    let tiangou = dispatch(&sandbox, &features, "conv-a", "u1", "/舔狗日记");
    assert!(
        tiangou.iter().any(|reply| reply.contains("自嘲文学")),
        "/舔狗日记 应返回自嘲文本，实际：{tiangou:?}"
    );

    let wtf = dispatch(&sandbox, &features, "conv-a", "u1", "/今日签");
    assert!(
        wtf.iter()
            .any(|reply| reply.contains("今日运势") && reply.contains("宜：")),
        "/今日签 应返回确定性运势，实际：{wtf:?}"
    );

    let novel = dispatch(&sandbox, &features, "conv-a", "u1", "/小说 三国");
    assert!(
        novel
            .iter()
            .any(|reply| reply.contains("三国演义") && reply.contains("天下大势")),
        "/小说 三国 应命中公版片段，实际：{novel:?}"
    );

    let pig = dispatch(&sandbox, &features, "conv-a", "u1", "/猪猪");
    assert!(
        pig.iter()
            .any(|reply| reply.contains("猪猪") && reply.contains("ω")),
        "/猪猪 应返回 ASCII 图案，实际：{pig:?}"
    );

    let event_add = dispatch(
        &sandbox,
        &features,
        "conv-event",
        "u1",
        "/事件 添加 2099-12-31 跨年",
    );
    assert!(
        event_add.iter().any(|reply| reply.contains("已记录")),
        "/事件 添加 应写入提醒，实际：{event_add:?}"
    );
    let event_list = dispatch(&sandbox, &features, "conv-event", "u1", "/事件");
    assert!(
        event_list
            .iter()
            .any(|reply| reply.contains("跨年") && reply.contains("还有")),
        "/事件 应列出剩余天数，实际：{event_list:?}"
    );

    let shindan = dispatch(&sandbox, &features, "conv-a", "u1", "/占卜 小明");
    assert!(
        shindan
            .iter()
            .any(|reply| reply.contains("本地占卜") && reply.contains("小明")),
        "/占卜 未配置端点时应走本地兜底，实际：{shindan:?}"
    );

    let hs = dispatch(&sandbox, &features, "conv-a", "u1", "/炉石 火球术");
    assert!(
        hs.iter().any(|reply| reply.contains("permissions.http")),
        "未授权 HTTP 时炉石应给出配置提示，实际：{hs:?}"
    );

    let guessmusic = dispatch(&sandbox, &features, "conv-a", "u1", "/猜歌 jay chou");
    assert!(
        guessmusic
            .iter()
            .any(|reply| reply.contains("permissions.http")),
        "未授权 HTTP 时猜歌应给出配置提示，实际：{guessmusic:?}"
    );

    let encrypted = dispatch(&sandbox, &features, "conv-a", "u1", "/加密 hello");
    assert!(
        encrypted.iter().any(|reply| reply.contains("uryyb")),
        "/加密 应对英文做 ROT13，实际：{encrypted:?}"
    );
    let decrypted = dispatch(&sandbox, &features, "conv-a", "u1", "/解密 uryyb");
    assert!(
        decrypted.iter().any(|reply| reply.contains("hello")),
        "/解密 应还原 ROT13，实际：{decrypted:?}"
    );

    let drawlots = dispatch(&sandbox, &features, "conv-a", "u1", "/抽签 3");
    assert!(
        drawlots
            .iter()
            .any(|reply| reply.contains("抽签结果（3 支）")),
        "/抽签 3 应返回三支签，实际：{drawlots:?}"
    );

    let emozi = dispatch(&sandbox, &features, "conv-a", "u1", "/颜文字 开心");
    assert!(
        emozi.iter().any(|reply| reply.contains("开心")),
        "/颜文字 应按情绪返回颜文字，实际：{emozi:?}"
    );

    let nihongo = dispatch(&sandbox, &features, "conv-a", "u1", "/日语语法 は");
    assert!(
        nihongo
            .iter()
            .any(|reply| reply.contains("主题") && reply.contains("例句")),
        "/日语语法 应返回语法卡，实际：{nihongo:?}"
    );

    let waka = dispatch(&sandbox, &features, "conv-a", "u1", "/百人一首 1");
    assert!(
        waka.iter()
            .any(|reply| reply.contains("第 1 首") && reply.contains("天智天皇")),
        "/百人一首 1 应返回第一首，实际：{waka:?}"
    );

    let book = dispatch(&sandbox, &features, "conv-a", "u1", "/书评 论语");
    assert!(
        book.iter()
            .any(|reply| reply.contains("论语") && reply.contains("学而时习之")),
        "/书评 应返回公版书摘，实际：{book:?}"
    );

    let b14 = dispatch(&sandbox, &features, "conv-a", "u1", "/b14加密 hello");
    let b14_cipher = payload(&b14, "b14加密：");
    let b14_round = dispatch(
        &sandbox,
        &features,
        "conv-a",
        "u1",
        &format!("/b14解密 {b14_cipher}"),
    );
    assert!(
        b14_round.iter().any(|reply| reply == "b14解密：hello"),
        "/b14 加解密应可逆，实际：{b14_round:?}"
    );

    let gua = dispatch(&sandbox, &features, "conv-a", "u1", "/六十四卦加密 你好");
    let gua_cipher = payload(&gua, "六十四卦加密：");
    let gua_round = dispatch(
        &sandbox,
        &features,
        "conv-a",
        "u1",
        &format!("/六十四卦解密 {gua_cipher}"),
    );
    assert!(
        gua_round.iter().any(|reply| reply == "六十四卦解密：你好"),
        "/六十四卦 加解密应可逆，实际：{gua_round:?}"
    );

    let deva = dispatch(&sandbox, &features, "conv-a", "u1", "/天城文加密 天城文");
    let deva_cipher = payload(&deva, "天城文加密：");
    let deva_round = dispatch(
        &sandbox,
        &features,
        "conv-a",
        "u1",
        &format!("/天城文解密 {deva_cipher}"),
    );
    assert!(
        deva_round.iter().any(|reply| reply == "天城文解密：天城文"),
        "/天城文 加解密应可逆，实际：{deva_round:?}"
    );

    let hitokoto = dispatch(&sandbox, &features, "conv-a", "u1", "/一言");
    assert!(
        hitokoto.iter().any(|reply| reply.contains("本地一言")),
        "/一言 应返回本地短句，实际：{hitokoto:?}"
    );

    let abbrev = dispatch(&sandbox, &features, "conv-a", "u1", "/缩写 yyds");
    assert!(
        abbrev.iter().any(|reply| reply.contains("永远的神")),
        "/缩写 应解释本地词表，实际：{abbrev:?}"
    );

    let vtb = dispatch(&sandbox, &features, "conv-a", "u1", "/主播语录");
    assert!(
        vtb.iter().any(|reply| reply.contains("原创虚拟主播口吻")),
        "/主播语录 应返回原创文本，实际：{vtb:?}"
    );

    let fish = dispatch(&sandbox, &features, "conv-fish", "u1", "/钓鱼");
    assert!(
        fish.iter().any(|reply| reply.contains("钓到")),
        "/钓鱼 应返回渔获，实际：{fish:?}"
    );
    let basket = dispatch(&sandbox, &features, "conv-fish", "u1", "/鱼篓");
    assert!(
        basket.iter().any(|reply| reply.contains("鱼篓")),
        "/鱼篓 应显示渔获，实际：{basket:?}"
    );
    let sold = dispatch(&sandbox, &features, "conv-fish", "u1", "/卖鱼");
    assert!(
        sold.iter().any(|reply| reply.contains("鱼币")),
        "/卖鱼 应结算鱼币，实际：{sold:?}"
    );
    let wallet = dispatch(&sandbox, &features, "conv-fish", "u1", "/钱包");
    assert!(
        wallet.iter().any(|reply| reply.contains("钓鱼鱼币")),
        "/钱包 应读取钓鱼鱼币，实际：{wallet:?}"
    );
    let wealth = dispatch(&sandbox, &features, "conv-fish", "u1", "/财富榜");
    assert!(
        wealth
            .iter()
            .any(|reply| reply.contains("财富榜") && reply.contains("鱼币")),
        "/财富榜 应汇总积分与钓鱼鱼币，实际：{wealth:?}"
    );

    let repeat_first = dispatch(&sandbox, &features, "conv-repeat", "u1", "复读测试");
    assert!(
        repeat_first.is_empty(),
        "第一次复读不应提醒，实际：{repeat_first:?}"
    );
    let _ = dispatch(&sandbox, &features, "conv-repeat", "u1", "复读测试");
    let repeat_third = dispatch(&sandbox, &features, "conv-repeat", "u1", "复读测试");
    assert!(
        repeat_third.iter().any(|reply| reply.contains("别复读")),
        "连续第三次复读应提醒，实际：{repeat_third:?}"
    );

    let sleep = dispatch(&sandbox, &features, "conv-a", "u1", "/晚安");
    assert!(
        sleep.iter().any(|reply| reply.contains("晚安，已记录")),
        "/晚安 应记录睡眠，实际：{sleep:?}"
    );
    let morning = dispatch(&sandbox, &features, "conv-a", "u1", "/早安");
    assert!(
        morning.iter().any(|reply| reply.contains("早安")),
        "/早安 应结算睡眠，实际：{morning:?}"
    );
    assert!(
        morning.iter().any(|reply| reply.contains("最近 1 次平均")),
        "/早安 应记录最近一次平均睡眠，实际：{morning:?}"
    );

    let bottle = dispatch(
        &sandbox,
        &features,
        "conv-a",
        "u1",
        "/扔漂流瓶 今晚月色很好",
    );
    assert!(
        bottle.iter().any(|reply| reply.contains("漂流瓶已扔")),
        "/扔漂流瓶 应写入漂流瓶，实际：{bottle:?}"
    );
    let picked = dispatch(&sandbox, &features, "conv-a", "u1", "/捞漂流瓶");
    assert!(
        picked.iter().any(|reply| reply.contains("今晚月色很好")),
        "/捞漂流瓶 应捞回内容，实际：{picked:?}"
    );

    let handou = dispatch(&sandbox, &features, "conv-a", "u1", "/猜成语");
    assert!(
        handou.iter().any(|reply| reply.contains("猜成语开始")),
        "/猜成语 应开局，实际：{handou:?}"
    );
    let handou_guess = dispatch(&sandbox, &features, "conv-a", "u1", "/猜成语 一马当先");
    assert!(
        handou_guess.iter().any(|reply| {
            reply.contains("还剩") || reply.contains("猜中了") || reply.contains("次数用完了")
        }),
        "/猜成语 猜测应返回反馈，实际：{handou_guess:?}"
    );

    let pick = dispatch(&sandbox, &features, "conv-a", "u1", "/选择 火锅 烧烤 面");
    assert!(
        pick.iter().any(|reply| reply.contains("选：")),
        "/选择 应返回一个选项，实际：{pick:?}"
    );
    let quote = dispatch(&sandbox, &features, "conv-a", "u1", "/语录");
    assert!(
        quote.iter().any(|reply| reply.contains("。")),
        "/语录 应返回一句语录，实际：{quote:?}"
    );

    let fortune = dispatch(&sandbox, &features, "conv-a", "u1", "/运势");
    assert!(
        fortune.iter().any(|reply| reply.contains("今日运势")),
        "/运势 应返回今日运势，实际：{fortune:?}"
    );

    let start = dispatch(&sandbox, &features, "conv-a", "u1", "/猜数字");
    assert!(
        start.iter().any(|reply| reply.contains("猜数字开始")),
        "/猜数字 应开局，实际：{start:?}"
    );
    let guess = dispatch(&sandbox, &features, "conv-a", "u1", "/猜 50");
    assert!(
        guess.iter().any(|reply| reply.contains("小了")
            || reply.contains("大了")
            || reply.contains("猜中了")),
        "/猜 应返回大小提示或命中，实际：{guess:?}"
    );

    // 测试 sandbox 的 HTTP 是全禁的：天气包应走失败提示，而不是真的联网。
    let weather = dispatch(&sandbox, &features, "conv-a", "u1", "/天气 北京");
    assert!(
        weather.iter().any(|reply| reply.contains("天气查询失败")),
        "未授权 HTTP 时天气应给出配置提示，实际：{weather:?}"
    );

    let music = dispatch(&sandbox, &features, "conv-a", "u1", "/点歌 晴天");
    assert!(
        music.iter().any(|reply| reply.contains("点歌失败")),
        "未授权 HTTP 时点歌应给出配置提示，实际：{music:?}"
    );

    let rss = dispatch(
        &sandbox,
        &features,
        "conv-a",
        "u1",
        "/订阅 https://example.com/feed.xml",
    );
    assert!(
        rss.iter().any(|reply| reply.contains("订阅读取失败")),
        "未授权 HTTP 时订阅应给出配置提示，实际：{rss:?}"
    );

    let created = dispatch(&sandbox, &features, "conv-a", "u1", "/投票 午餐 | 面 | 饭");
    assert!(
        created.iter().any(|reply| reply.contains("投票：午餐")),
        "/投票 应创建投票，实际：{created:?}"
    );
    let vote = dispatch(&sandbox, &features, "conv-a", "u1", "/投 1");
    assert!(
        vote.iter().any(|reply| reply.contains("已投给「面」")),
        "/投 应记录选票，实际：{vote:?}"
    );
    let result = dispatch(&sandbox, &features, "conv-a", "u1", "/结束投票");
    assert!(
        result.iter().any(|reply| reply.contains("面：1 票")),
        "/结束投票 应给出结果，实际：{result:?}"
    );

    let risk = dispatch(&sandbox, &features, "conv-b", "u1", "加微信领福利");
    assert!(
        risk.iter().any(|reply| reply.contains("风控词")),
        "命中风控词应提醒，实际：{risk:?}"
    );
    let risk_again = dispatch(&sandbox, &features, "conv-b", "u1", "加微信领福利");
    assert!(
        risk_again.is_empty(),
        "十分钟内重复风控不应重复提醒，实际：{risk_again:?}"
    );
    let risk_count = state
        .kv
        .lock()
        .expect("kv")
        .get("risk:conv-b:u1")
        .cloned()
        .expect("风控命中应写入 risk:<conversation>:<sender>");
    assert_eq!(risk_count, json!(2), "两次命中都要计数");

    let custom_risk = dispatch(&sandbox, &features, "conv-guard-custom", "u1", "群里有内鬼");
    assert!(
        custom_risk.iter().any(|reply| reply.contains("风控词")),
        "配置里的自定义风控词应生效，实际：{custom_risk:?}"
    );

    for index in 0..5 {
        let flood = dispatch(
            &sandbox,
            &features,
            "conv-c",
            "u2",
            &format!("哈哈 {index}"),
        );
        assert!(flood.is_empty(), "前 5 条应沉默，实际：{flood:?}");
    }
    let sixth = dispatch(&sandbox, &features, "conv-c", "u2", "哈哈 5");
    assert!(
        sixth.iter().any(|reply| reply.contains("6 条")),
        "第 6 条应触发刷屏提醒，实际：{sixth:?}"
    );
}
#[test]
fn support_ticket_bridge_lists_the_ticket_created_by_support() {
    let project = Project::preset("support-kb");
    let compiled = compile_project(&project.0).expect("support-kb 应编译");
    let features = all_enabled(compiled.features());
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state.clone());

    let created = dispatch(
        &sandbox,
        &features,
        "conv-ticket",
        "u1",
        "/反馈 退款 订单号 123",
    );
    assert!(
        created.iter().any(|reply| reply.contains("已记录工单")),
        "support 应创建工单，实际：{created:?}"
    );
    let listed = dispatch(&sandbox, &features, "conv-ticket", "u1", "/工单列表");
    assert!(
        listed
            .iter()
            .any(|reply| reply.contains("未关闭工单") && reply.contains("退款")),
        "ticket 应看到 support 写入的工单，实际：{listed:?}"
    );
    let mine = dispatch(&sandbox, &features, "conv-ticket", "u1", "/我的工单");
    assert!(
        mine.iter().any(|reply| reply.contains("退款")),
        "我的工单应列出本人提交的工单，实际：{mine:?}"
    );

    let ended = dispatch(&sandbox, &features, "conv-ticket", "u1", "/结束人工");
    assert!(
        ended
            .iter()
            .any(|reply| reply.contains("已结束本次人工会话")),
        "support 应能结束人工，实际：{ended:?}"
    );
    let current = state
        .kv
        .lock()
        .expect("kv")
        .get("ticket:conv-ticket")
        .cloned()
        .expect("结束人工应保留工单供工坊查看");
    assert_eq!(current["status"], json!("closed"), "主记录应标记为已结束");
    assert!(
        current["closedAt"].is_number(),
        "主记录应写 closedAt：{current}"
    );
    assert!(
        !state
            .kv
            .lock()
            .expect("kv")
            .contains_key("handoff:conv-ticket"),
        "结束人工应撤掉 handoff"
    );
}

#[test]
fn ticket_commands_sync_the_current_ticket_and_clear_handoff() {
    let project = Project::preset("support-kb");
    let compiled = compile_project(&project.0).expect("support-kb 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "ticket" {
            feature.config = json!({ "agents": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state.clone());

    let created = dispatch(
        &sandbox,
        &features,
        "conv-sync",
        "u2",
        "/反馈 退款 订单号 123",
    );
    assert!(
        created.iter().any(|reply| reply.contains("已记录工单")),
        "support 应先建工单，实际：{created:?}"
    );
    let ledger = state
        .kv
        .lock()
        .expect("kv")
        .get("tickets:conv-sync")
        .cloned()
        .expect("support 应写台账");
    let id = ledger[0]["id"]
        .as_str()
        .expect("台账应有工单 ID")
        .to_owned();
    assert!(
        state
            .kv
            .lock()
            .expect("kv")
            .contains_key("handoff:conv-sync"),
        "support 建单应进入人工接管"
    );

    let claimed = dispatch(
        &sandbox,
        &features,
        "conv-sync",
        "u1",
        &format!("/认领工单 {id}"),
    );
    assert!(
        claimed.iter().any(|reply| reply.contains("已认领工单")),
        "客服应能认领工单，实际：{claimed:?}"
    );
    let current = state
        .kv
        .lock()
        .expect("kv")
        .get("ticket:conv-sync")
        .cloned()
        .expect("主记录应还在");
    assert_eq!(current["status"], json!("claimed"), "主记录要同步为处理中");
    assert_eq!(current["owner"], json!("u1"), "主记录要记认领人");

    let closed = dispatch(
        &sandbox,
        &features,
        "conv-sync",
        "u1",
        &format!("/关闭工单 {id} 已退款"),
    );
    assert!(
        closed.iter().any(|reply| reply.contains("已关闭")),
        "客服应能关闭工单，实际：{closed:?}"
    );
    let current = state
        .kv
        .lock()
        .expect("kv")
        .get("ticket:conv-sync")
        .cloned()
        .expect("主记录应还在");
    assert_eq!(current["status"], json!("closed"), "主记录要同步为已关闭");
    assert_eq!(current["note"], json!("已退款"), "备注要写回主记录");
    assert!(
        !state
            .kv
            .lock()
            .expect("kv")
            .contains_key("handoff:conv-sync"),
        "关闭当前工单要撤掉人工接管"
    );
    let ledger = state
        .kv
        .lock()
        .expect("kv")
        .get("tickets:conv-sync")
        .cloned()
        .expect("台账应还在");
    assert_eq!(ledger[0]["status"], json!("closed"));
    assert_eq!(ledger[0]["note"], json!("已退款"));
}

#[test]
fn hr_helpdesk_kb_accepts_a_manager_entry_and_answers_it() {
    let project = Project::preset("hr-helpdesk");
    let compiled = compile_project(&project.0).expect("hr-helpdesk 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "kb" {
            feature.config = json!({ "managers": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let added = dispatch(
        &sandbox,
        &features,
        "conv-hr",
        "u1",
        "/添加知识 年假|每年 10 天",
    );
    assert!(
        added.iter().any(|reply| reply.contains("已写入知识库")),
        "知识库管理员应能写入条目，实际：{added:?}"
    );
    let asked = dispatch(&sandbox, &features, "conv-hr", "u2", "/问知识 年假");
    assert!(
        asked.iter().any(|reply| reply.contains("每年 10 天")),
        "知识库应返回刚写入的答案，实际：{asked:?}"
    );
}

#[test]
fn education_tutor_asks_answers_and_tracks_progress() {
    let project = Project::preset("education-tutor");
    let compiled = compile_project(&project.0).expect("education-tutor 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "study" {
            feature.config = json!({ "managers": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let question = dispatch(&sandbox, &features, "conv-study", "u1", "/出题");
    assert!(
        question
            .iter()
            .any(|reply| reply.contains("题目：") && reply.contains("发 /答题")),
        "出题应给出题目和答题提示，实际：{question:?}"
    );
    let answered = dispatch(&sandbox, &features, "conv-study", "u1", "/答题 A");
    assert!(
        answered
            .iter()
            .any(|reply| reply.contains("当前成绩：") && reply.contains("/1")),
        "答题应更新成绩，实际：{answered:?}"
    );
    let progress = dispatch(&sandbox, &features, "conv-study", "u1", "/学习进度");
    assert!(
        progress
            .iter()
            .any(|reply| reply.contains("答题：") && reply.contains("错题：")),
        "学习进度应汇总成绩与错题，实际：{progress:?}"
    );
    let added = dispatch(
        &sandbox,
        &features,
        "conv-study",
        "u1",
        "/添加题目 1+1|1|2|3|4|2|算术",
    );
    assert!(
        added.iter().any(|reply| reply.contains("已加入题库")),
        "出题人应能添加自定义题目，实际：{added:?}"
    );
    let deleted = dispatch(&sandbox, &features, "conv-study", "u1", "/删除题目 1+1");
    assert!(
        deleted.iter().any(|reply| reply.contains("已删除题目")),
        "出题人应能删除自定义题目，实际：{deleted:?}"
    );
}

#[test]
fn booking_desk_books_lists_and_cancels_a_slot() {
    let project = Project::preset("booking-desk");
    let compiled = compile_project(&project.0).expect("booking-desk 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "booking" {
            feature.config = json!({ "managers": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let listed = dispatch(&sandbox, &features, "conv-booking", "u1", "/预约列表");
    assert!(
        listed
            .iter()
            .any(|reply| reply.contains("S1") && reply.contains("0/3")),
        "默认应带三个时段且名额为空，实际：{listed:?}"
    );
    let booked = dispatch(&sandbox, &features, "conv-booking", "u1", "/预约 S1");
    assert!(
        booked.iter().any(|reply| reply.contains("预约成功：S1")),
        "预约 S1 应成功，实际：{booked:?}"
    );
    let mine = dispatch(&sandbox, &features, "conv-booking", "u1", "/我的预约");
    assert!(
        mine.iter()
            .any(|reply| reply.contains("S1") && reply.contains("1/3")),
        "我的预约应显示 S1 已占一个名额，实际：{mine:?}"
    );
    let cancelled = dispatch(&sandbox, &features, "conv-booking", "u1", "/取消预约 S1");
    assert!(
        cancelled
            .iter()
            .any(|reply| reply.contains("已取消预约 S1")),
        "取消预约应成功，实际：{cancelled:?}"
    );
    let again = dispatch(&sandbox, &features, "conv-booking", "u1", "/我的预约");
    assert!(
        again.iter().any(|reply| reply.contains("还没有预约")),
        "取消后我的预约应为空，实际：{again:?}"
    );
    let removed = dispatch(&sandbox, &features, "conv-booking", "u1", "/删除时段 S3");
    assert!(
        removed.iter().any(|reply| reply.contains("已删除时段 S3")),
        "排班管理员应能删除时段，实际：{removed:?}"
    );
    let after = dispatch(&sandbox, &features, "conv-booking", "u1", "/预约列表");
    assert!(
        !after.iter().any(|reply| reply.contains("S3")),
        "删除后的时段不应再出现在列表里，实际：{after:?}"
    );
}

#[test]
fn content_creator_moves_a_topic_from_idea_to_published_with_metrics() {
    let project = Project::preset("content-creator");
    let compiled = compile_project(&project.0).expect("content-creator 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "content" {
            feature.config = json!({ "managers": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let created = dispatch(
        &sandbox,
        &features,
        "conv-content",
        "u1",
        "/选题 双十二预告 | 小红书",
    );
    let created_payload = payload(&created, "已创建选题 ");
    let id = created_payload
        .split('：')
        .next()
        .expect("创建回复应带内容 ID")
        .to_owned();
    assert!(
        created.iter().any(|reply| reply.contains("小红书")),
        "选题应记住渠道，实际：{created:?}"
    );

    let written = dispatch(
        &sandbox,
        &features,
        "conv-content",
        "u1",
        &format!("/写稿 {id}|这是一篇双十二预热正文"),
    );
    assert!(
        written
            .iter()
            .any(|reply| reply.contains("已写入") && reply.contains("字")),
        "写稿应写入正文，实际：{written:?}"
    );

    let scheduled = dispatch(
        &sandbox,
        &features,
        "conv-content",
        "u1",
        &format!("/排期 {id}|2026-12-05 20:00"),
    );
    assert!(
        scheduled.iter().any(|reply| reply.contains("已排期")),
        "运营应能排期，实际：{scheduled:?}"
    );

    let calendar = dispatch(&sandbox, &features, "conv-content", "u1", "/内容日历");
    assert!(
        calendar
            .iter()
            .any(|reply| reply.contains("2026-12-05 20:00") && reply.contains("双十二")),
        "内容日历应显示排期，实际：{calendar:?}"
    );

    let published = dispatch(
        &sandbox,
        &features,
        "conv-content",
        "u1",
        &format!("/标记发布 {id}|https://example.com/post"),
    );
    assert!(
        published.iter().any(|reply| reply.contains("已标记发布")),
        "运营应能标记发布，实际：{published:?}"
    );

    let reviewed = dispatch(
        &sandbox,
        &features,
        "conv-content",
        "u1",
        &format!("/内容复盘 {id}|1000|80"),
    );
    assert!(
        reviewed.iter().any(|reply| reply.contains("互动率 8.0%")),
        "复盘应计算互动率，实际：{reviewed:?}"
    );

    let stats = dispatch(&sandbox, &features, "conv-content", "u1", "/内容统计");
    assert!(
        stats
            .iter()
            .any(|reply| reply.contains("已填复盘 1 条") && reply.contains("互动率 8.0%")),
        "内容统计应汇总复盘数据，实际：{stats:?}"
    );

    let removed = dispatch(
        &sandbox,
        &features,
        "conv-content",
        "u1",
        &format!("/删除内容 {id}"),
    );
    assert!(
        removed.iter().any(|reply| reply.contains("已删除")),
        "运营应能删除内容，实际：{removed:?}"
    );
}

#[test]
fn crm_desk_tracks_a_customer_through_follow_up_and_won() {
    let project = Project::preset("crm-desk");
    let compiled = compile_project(&project.0).expect("crm-desk 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "crm" {
            feature.config = json!({ "managers": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let created = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        "/新增客户 张先生 | 官网 | 想了解企业版报价",
    );
    let created_payload = payload(&created, "已创建客户 ");
    let id = created_payload
        .split('：')
        .next()
        .expect("创建回复应带客户 ID")
        .to_owned();

    let followed = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        &format!("/跟进客户 {id}|第一次电话，确认 20 人团队"),
    );
    assert!(
        followed
            .iter()
            .any(|reply| reply.contains("已记录") && reply.contains("已联系")),
        "跟进应推进到已联系，实际：{followed:?}"
    );

    let advanced = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        &format!("/推进客户 {id}|方案中|已发企业版方案"),
    );
    assert!(
        advanced.iter().any(|reply| reply.contains("方案中")),
        "负责人应能推进阶段，实际：{advanced:?}"
    );

    let estimated = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        &format!("/预计金额 {id}|9000"),
    );
    assert!(
        estimated
            .iter()
            .any(|reply| reply.contains("预计金额") && reply.contains("9000")),
        "负责人应能填写预计金额，实际：{estimated:?}"
    );

    let pipeline = dispatch(&sandbox, &features, "conv-crm", "u1", "/销售漏斗");
    assert!(
        pipeline
            .iter()
            .any(|reply| reply.contains("管线金额 9000 元")),
        "未成交客户的预计金额应计入管线，实际：{pipeline:?}"
    );

    let won = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        &format!("/成交客户 {id}|1.2万"),
    );
    assert!(
        won.iter().any(|reply| reply.contains("金额 12000 元")),
        "成交应支持万元写法，实际：{won:?}"
    );

    let detail = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        &format!("/客户详情 {id}"),
    );
    assert!(
        detail
            .iter()
            .any(|reply| reply.contains("已成交") && reply.contains("12000")),
        "客户详情应显示阶段和金额，实际：{detail:?}"
    );

    let funnel = dispatch(&sandbox, &features, "conv-crm", "u1", "/销售漏斗");
    assert!(
        funnel
            .iter()
            .any(|reply| reply.contains("已成交 1") && reply.contains("已成交金额 12000 元")),
        "销售漏斗应汇总成交，实际：{funnel:?}"
    );

    let assigned = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        &format!("/分配客户 {id}|u2"),
    );
    assert!(
        assigned.iter().any(|reply| reply.contains("分配给 u2")),
        "管理员应能分配客户，实际：{assigned:?}"
    );

    let mine = dispatch(&sandbox, &features, "conv-crm", "u2", "/我的客户");
    assert!(
        mine.iter().any(|reply| reply.contains("张先生")),
        "新负责人应能在我的客户里看到，实际：{mine:?}"
    );

    let removed = dispatch(
        &sandbox,
        &features,
        "conv-crm",
        "u1",
        &format!("/删除客户 {id}"),
    );
    assert!(
        removed.iter().any(|reply| reply.contains("已删除")),
        "管理员应能删除客户，实际：{removed:?}"
    );
}

#[test]
fn recruiting_desk_publishes_a_job_and_runs_an_interview() {
    let project = Project::preset("recruiting-desk");
    let compiled = compile_project(&project.0).expect("recruiting-desk 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "recruiting" {
            feature.config = json!({ "managers": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let job = dispatch(
        &sandbox,
        &features,
        "conv-recruiting",
        "u1",
        "/发布职位 后端工程师 | 技术部 | Rust 与 TypeScript",
    );
    let job_payload = payload(&job, "已发布职位 ");
    let job_id = job_payload
        .split('：')
        .next()
        .expect("发布回复应带职位 ID")
        .to_owned();

    let candidate = dispatch(
        &sandbox,
        &features,
        "conv-recruiting",
        "u1",
        &format!("/新增候选人 李明 | {job_id} | 内推 | lili@example.com"),
    );
    let candidate_payload = payload(&candidate, "已添加候选人 ");
    let candidate_id = candidate_payload
        .split('：')
        .next()
        .expect("添加回复应带候选人 ID")
        .to_owned();

    let scheduled = dispatch(
        &sandbox,
        &features,
        "conv-recruiting",
        "u1",
        &format!("/安排面试 {candidate_id}|2026-12-06 14:00|u1"),
    );
    assert!(
        scheduled.iter().any(|reply| reply.contains("已安排")),
        "招聘管理员应能安排面试，实际：{scheduled:?}"
    );

    let agenda = dispatch(&sandbox, &features, "conv-recruiting", "u1", "/面试日程");
    assert!(
        agenda
            .iter()
            .any(|reply| reply.contains("李明") && reply.contains("2026-12-06 14:00")),
        "面试日程应显示候选人和时间，实际：{agenda:?}"
    );

    let feedback = dispatch(
        &sandbox,
        &features,
        "conv-recruiting",
        "u1",
        &format!("/面试反馈 {candidate_id}|通过|5|基础扎实"),
    );
    assert!(
        feedback
            .iter()
            .any(|reply| reply.contains("已发 Offer") && reply.contains("5 分")),
        "面试反馈应进入 Offer 阶段，实际：{feedback:?}"
    );

    let hired = dispatch(
        &sandbox,
        &features,
        "conv-recruiting",
        "u1",
        &format!("/推进候选人 {candidate_id}|已入职"),
    );
    assert!(
        hired.iter().any(|reply| reply.contains("已入职")),
        "管理员应能推进到入职，实际：{hired:?}"
    );

    let funnel = dispatch(&sandbox, &features, "conv-recruiting", "u1", "/招聘漏斗");
    assert!(
        funnel
            .iter()
            .any(|reply| reply.contains("入职 1") && reply.contains("入职率 100.0%")),
        "招聘漏斗应汇总入职，实际：{funnel:?}"
    );

    let closed = dispatch(
        &sandbox,
        &features,
        "conv-recruiting",
        "u1",
        &format!("/关闭职位 {job_id}"),
    );
    assert!(
        closed.iter().any(|reply| reply.contains("已关闭职位")),
        "管理员应能关闭职位，实际：{closed:?}"
    );

    let removed = dispatch(
        &sandbox,
        &features,
        "conv-recruiting",
        "u1",
        &format!("/删除候选人 {candidate_id}"),
    );
    assert!(
        removed.iter().any(|reply| reply.contains("已删除候选人")),
        "管理员应能删除候选人，实际：{removed:?}"
    );
}

#[test]
fn live_ops_runs_a_session_giveaway_and_control_keywords() {
    let project = Project::preset("live-ops");
    let compiled = compile_project(&project.0).expect("live-ops 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "liveops" {
            feature.config = json!({ "managers": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let opened = dispatch(
        &sandbox,
        &features,
        "conv-live",
        "u1",
        "/开播 双十二场 | 抖音",
    );
    assert!(
        opened.iter().any(|reply| reply.contains("已开播")),
        "运营应能开播，实际：{opened:?}"
    );

    let segment = dispatch(
        &sandbox,
        &features,
        "conv-live",
        "u1",
        "/上讲解 羽绒服 | 90 绒，点击 1 号链接",
    );
    assert!(
        segment.iter().any(|reply| reply.contains("已上讲解 1")),
        "运营应能上讲解，实际：{segment:?}"
    );

    let giveaway = dispatch(&sandbox, &features, "conv-live", "u1", "/弹幕抽奖 想要 | 2");
    assert!(
        giveaway
            .iter()
            .any(|reply| reply.contains("已发起弹幕抽奖")),
        "运营应能发起抽奖，实际：{giveaway:?}"
    );

    let entry_one = dispatch(&sandbox, &features, "conv-live", "u1", "想要");
    assert!(
        entry_one
            .iter()
            .any(|reply| reply.contains("已记录抽奖参与")),
        "普通消息里的关键词应记录参与，实际：{entry_one:?}"
    );
    let entry_two = dispatch(&sandbox, &features, "conv-live", "u2", "我也想要");
    assert!(
        entry_two
            .iter()
            .any(|reply| reply.contains("已记录抽奖参与")),
        "第二位观众也应能参与，实际：{entry_two:?}"
    );

    let drawn = dispatch(&sandbox, &features, "conv-live", "u1", "/抽奖开奖");
    assert!(
        drawn
            .iter()
            .any(|reply| reply.contains("抽奖开奖") && reply.contains("共 2 人参与")),
        "运营应能开奖，实际：{drawn:?}"
    );

    let stats = dispatch(
        &sandbox,
        &features,
        "conv-live",
        "u1",
        "/直播数据 1200 | 1500 | 300",
    );
    assert!(
        stats
            .iter()
            .any(|reply| reply.contains("观看 1200") && reply.contains("互动 300")),
        "运营应能写直播数据，实际：{stats:?}"
    );

    let control = dispatch(
        &sandbox,
        &features,
        "conv-live",
        "u1",
        "/场控 尺码 | 点 1 号链接看尺码表",
    );
    assert!(
        control.iter().any(|reply| reply.contains("已设置场控词")),
        "运营应能设置场控词，实际：{control:?}"
    );
    let control_hit = dispatch(&sandbox, &features, "conv-live", "u2", "尺码怎么看");
    assert!(
        control_hit
            .iter()
            .any(|reply| reply.contains("点 1 号链接看尺码表")),
        "普通消息应触发场控词，实际：{control_hit:?}"
    );

    let board = dispatch(&sandbox, &features, "conv-live", "u1", "/直播看板");
    assert!(
        board
            .iter()
            .any(|reply| reply.contains("直播中") && reply.contains("讲解 1 段")),
        "直播看板应显示场次状态，实际：{board:?}"
    );

    let ended = dispatch(&sandbox, &features, "conv-live", "u1", "/下播");
    assert!(
        ended.iter().any(|reply| reply.contains("已下播")),
        "运营应能下播，实际：{ended:?}"
    );

    let review = dispatch(&sandbox, &features, "conv-live", "u1", "/直播复盘");
    assert!(
        review
            .iter()
            .any(|reply| reply.contains("直播复盘") && reply.contains("观看 1200")),
        "复盘应显示数据，实际：{review:?}"
    );

    let removed = dispatch(&sandbox, &features, "conv-live", "u1", "/删除场控 尺码");
    assert!(
        removed.iter().any(|reply| reply.contains("已删除场控词")),
        "运营应能删除场控词，实际：{removed:?}"
    );
}

#[test]
fn voice_agent_creates_a_ticket_and_completes_a_callback() {
    let project = Project::preset("voice-agent");
    let compiled = compile_project(&project.0).expect("voice-agent 应编译");
    let mut features = all_enabled(compiled.features());
    for feature in &mut features {
        if feature.id == "voice" {
            feature.config = json!({ "managers": ["u1"] });
        }
        if feature.id == "ticket" {
            feature.config = json!({ "agents": ["u1"] });
        }
    }
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state);

    let greeting = dispatch(
        &sandbox,
        &features,
        "conv-voice",
        "u1",
        "/语音话术 欢迎致电测试客服",
    );
    assert!(
        greeting
            .iter()
            .any(|reply| reply.contains("已更新语音开场白")),
        "管理员应能改开场白，实际：{greeting:?}"
    );

    let menu = dispatch(&sandbox, &features, "conv-voice", "u1", "/语音菜单");
    assert!(
        menu.iter()
            .any(|reply| reply.contains("欢迎致电测试客服") && reply.contains("语音工单")),
        "语音菜单应带开场白和工单入口，实际：{menu:?}"
    );

    let created = dispatch(
        &sandbox,
        &features,
        "conv-voice",
        "u2",
        "/语音工单 订单一直没发货",
    );
    let created_text = payload(&created, "已创建语音工单 ");
    let callback_id = created_text
        .split("回拨队列 ")
        .nth(1)
        .expect("创建回复应带回拨 ID")
        .trim_end_matches('。')
        .to_owned();

    let queue = dispatch(&sandbox, &features, "conv-voice", "u1", "/回拨队列");
    assert!(
        queue
            .iter()
            .any(|reply| reply.contains("待处理回拨") && reply.contains("订单一直没发货")),
        "客服应能看到回拨队列，实际：{queue:?}"
    );

    let claimed = dispatch(
        &sandbox,
        &features,
        "conv-voice",
        "u1",
        &format!("/认领回拨 {callback_id}"),
    );
    assert!(
        claimed.iter().any(|reply| reply.contains("已认领回拨")),
        "客服应能认领回拨，实际：{claimed:?}"
    );

    let completed = dispatch(
        &sandbox,
        &features,
        "conv-voice",
        "u1",
        &format!("/完成回拨 {callback_id}|已电话联系，补发优惠券"),
    );
    assert!(
        completed.iter().any(|reply| reply.contains("已完成回拨")),
        "客服应能完成回拨，实际：{completed:?}"
    );

    let status = dispatch(&sandbox, &features, "conv-voice", "u1", "/语音状态");
    assert!(
        status
            .iter()
            .any(|reply| reply.contains("ASR：未接入") && reply.contains("已完成 1")),
        "语音状态应说明 ASR 边界和回拨统计，实际：{status:?}"
    );

    let tickets = dispatch(&sandbox, &features, "conv-voice", "u1", "/工单列表");
    assert!(
        tickets
            .iter()
            .any(|reply| reply.contains("未关闭工单") && reply.contains("订单一直没发货")),
        "语音工单应能被 ticket 包看到，实际：{tickets:?}"
    );

    let removed = dispatch(
        &sandbox,
        &features,
        "conv-voice",
        "u1",
        &format!("/删除回拨 {callback_id}"),
    );
    assert!(
        removed.iter().any(|reply| reply.contains("已删除回拨")),
        "管理员应能删除回拨，实际：{removed:?}"
    );
}

#[test]
fn basic_feature_is_injected_and_reports_ids_only_in_private() {
    let project = Project::preset("support-kb");
    let compiled = compile_project(&project.0).expect("support-kb 应编译");
    let features = all_enabled(compiled.features());
    assert!(
        features.iter().any(|feature| feature.id == "basic"),
        "所有 preset 应自动带 basic，实际：{:?}",
        features
            .iter()
            .map(|feature| &feature.id)
            .collect::<Vec<_>>()
    );
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");

    let ping = dispatch(&sandbox, &features, "conv-basic", "u1", "/ping");
    assert!(
        ping.iter().any(|reply| reply.starts_with("pong")),
        "`/ping` 应回 pong，实际：{ping:?}"
    );

    let about = dispatch(&sandbox, &features, "conv-basic", "u1", "/关于");
    assert!(
        about.iter().any(|reply| {
            reply.contains("基础 Bot 运行正常")
                && reply.contains("/ping")
                && reply.contains("/我的ID")
        }),
        "`/关于` 应列出基础命令，实际：{about:?}"
    );
    assert!(
        about.iter().any(|reply| reply.contains("本会话已启用")),
        "`/关于` 应列出本会话已启用的功能，实际：{about:?}"
    );

    let group_id = dispatch(&sandbox, &features, "conv-basic", "u1", "/我的ID");
    assert!(
        group_id.iter().any(|reply| reply.contains("请私聊")),
        "群聊不应暴露平台 ID，实际：{group_id:?}"
    );

    let private_id = dispatch_kind(
        &sandbox,
        &features,
        "conv-basic",
        "u1",
        "private",
        "/我的ID",
    );
    assert!(
        private_id
            .iter()
            .any(|reply| reply.contains("senderId：u1")
                && reply.contains("conversationId：conv-basic")),
        "私聊应显示 senderId / conversationId，实际：{private_id:?}"
    );
}

#[test]
fn every_preset_routes_its_starter_feature() {
    let cases = [
        ("community-admin", "/欢迎", "欢迎"),
        ("community-fun", "/投票 午餐 | 面 | 饭", "投票"),
        ("community-moderator", "/管理记录", "管理动作"),
        ("support-kb", "退款怎么办", "订单号"),
        ("utility-query", "/待办 买牛奶", "第 1 条"),
        ("game-economy", "/商店", "商店"),
        ("game-community", "/组队 测试 3", "已创建队伍"),
        ("feed-push", "/订阅源 https://example.com/rss", "已订阅"),
        ("ai-companion", "/心情 还好", "记下了"),
        ("workflow-approval", "/发起审批 采购 | 测试", "已提交审批"),
        ("commerce-sales", "/商品", "P001"),
        ("hr-helpdesk", "/知识库", "知识库共"),
        ("it-helpdesk", "/工单列表", "没有未关闭工单"),
        ("education-tutor", "/出题", "题目："),
        ("booking-desk", "/预约列表", "可预约时段"),
        ("content-creator", "/选题 新品发布 | 小红书", "已创建选题"),
        (
            "crm-desk",
            "/新增客户 张先生 | 官网 | 想了解报价",
            "已创建客户",
        ),
        ("recruiting-desk", "/职位列表", "还没有职位"),
        ("live-ops", "/直播看板", "还没有开播"),
        ("voice-agent", "/语音菜单", "语音工单"),
    ];
    for (preset, text, expected) in cases {
        let project = Project::preset(preset);
        let compiled = compile_project(&project.0).expect("preset 应编译");
        let features = all_enabled(compiled.features());
        assert!(!features.is_empty(), "{preset} 至少应有一个功能包");
        let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
            .expect("启动 isolate");
        let state = Arc::new(MemoryState::default());
        sandbox.set_state(state.clone(), state);
        let replies = dispatch(&sandbox, &features, "conv-preset", "u1", text);
        assert!(
            replies.iter().any(|reply| reply.contains(expected)),
            "preset {preset} 的 `{text}` 应包含 `{expected}`，实际：{replies:?}"
        );
    }
}

fn dispatch_group_event(
    sandbox: &Sandbox,
    features: &[FeatureState],
    conversation: &str,
    event_type: &str,
    actor: &str,
    target: Option<&str>,
) -> Vec<String> {
    static NEXT_EVENT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_EVENT_ID.fetch_add(1, Ordering::SeqCst);
    let event = json!({
        "botId": BOT,
        "conversationId": conversation,
        "senderId": actor,
        "messageId": format!("evt-{id}"),
        "externalId": format!("evt-{id}"),
        "kind": "group",
        "conversationExternalId": conversation,
        "receivedAt": 1_700_000_000_000_i64 + i64::try_from(id).unwrap_or(0),
        "text": "",
        "raw": {},
        "eventType": event_type,
        "actorId": actor,
        "targetId": target,
        "operatorId": null,
        "features": features,
    });
    let outcome = sandbox
        .dispatch(&event)
        .unwrap_or_else(|error| panic!("群事件 `{event_type}` 应成功：{error}"));
    outcome.replies
}

#[test]
fn admin_feature_auto_welcomes_and_records_group_events() {
    let project = Project::preset("community-admin");
    let compiled = compile_project(&project.0).expect("preset 应编译");
    let features = all_enabled(compiled.features());
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");
    let state = Arc::new(MemoryState::default());
    sandbox.set_state(state.clone(), state.clone());

    let set = dispatch(
        &sandbox,
        &features,
        "conv-events",
        "u1",
        "/设置欢迎 欢迎 {user} 来到本群",
    );
    assert!(
        set.iter().any(|reply| reply.contains("欢迎语已更新")),
        "设置欢迎应成功，实际：{set:?}"
    );

    let welcome = dispatch_group_event(
        &sandbox,
        &features,
        "conv-events",
        "member_joined",
        "u-9",
        None,
    );
    assert!(
        welcome.iter().any(|reply| reply == "欢迎 u-9 来到本群"),
        "入群事件应自动发送欢迎语，实际：{welcome:?}"
    );

    let request = dispatch_group_event(
        &sandbox,
        &features,
        "conv-events",
        "join_request",
        "u-10",
        None,
    );
    assert!(
        request.iter().any(|reply| reply.contains("入群验证")),
        "入群申请应返回验证说明，实际：{request:?}"
    );

    let _ = dispatch_group_event(
        &sandbox,
        &features,
        "conv-events",
        "message_recalled",
        "u-9",
        Some("message-42"),
    );
    let _ = dispatch_group_event(
        &sandbox,
        &features,
        "conv-events",
        "poked",
        "u-11",
        Some("bot-1"),
    );
    let log = state
        .kv
        .lock()
        .expect("kv")
        .get("admin:log:conv-events")
        .cloned()
        .expect("管理日志应写入");
    let text = log.to_string();
    assert!(
        text.contains("message-42"),
        "撤回事件应写入管理日志：{text}"
    );
    assert!(text.contains("u-9"), "撤回事件应记录发送者：{text}");
    assert!(text.contains("戳一戳"), "戳一戳应写入管理日志：{text}");
    assert!(text.contains("bot-1"), "戳一戳应记录目标：{text}");
}
