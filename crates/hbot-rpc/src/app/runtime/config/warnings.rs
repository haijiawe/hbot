use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

/// 一条被 `serde_ignored` 报上来的、被忽略的键。
struct IgnoredField {
    /// 渲染后的完整路径，如 `bots[0].clientSecert`。
    path: String,
    /// 最近似的已知字段；给不出就是 `None`（此时只报"已忽略"，不猜）。
    suggestion: Option<&'static str>,
}

/// 每个进程里已经告过警的 `(配置文件, 字段路径)`。
///
/// 为什么要去重：解析入口会被**重试路径反复调用**（bot 重连、每次 `agent_send` 都重新
/// 解析 provider 配置），同一批 typo 每次都刷一遍会把真正的运行日志淹掉。
///
/// 粒度是"文件 + 字段"而不是"整份文件"：用户改好一个 typo 又写错另一个字段时，新字段
/// 仍然会告警——把那一条也吞掉就会让"改了还是没反应"重现。重启进程后全部重新告警。
static WARNED_UNKNOWN_FIELDS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// 允许给建议的最大编辑距离。判据只有两条：距离 ≤ 2，或已知字段是未知键的前缀。
const MAX_SUGGESTION_DISTANCE: usize = 2;

/// 用 [`serde_ignored`] 反序列化：未知字段 → 每个键一条 `tracing::warn!`，**解析照常成功**。
///
/// # 为什么不是 `#[serde(deny_unknown_fields)]`
///
/// `bots.json` / `agent.json` 都是用户手写的，而 JSON 没有注释语法——想留一句说明，
/// 最自然的写法就是加一个 `_说明` 这样的键（演示项目 `projects/qqdemo/bots.json` 里
/// 就是这么写的）。硬拒会把"写一行备注"变成"整个应用拒绝启动"，代价与收益完全不对等。
/// 所以这里选择告警：拼错的字段名会被看见，备注键不挡路。
///
/// `_` 开头的键因此既不告警也不失败，这是**产品决定**，不是漏判。
///
/// # 与既有解析行为的边界
///
/// 只有"多出来的键"走这条路。字段类型错、缺必填、JSON 语法错、文档后面多余的尾随内容
/// 依旧返回 `serde_json::Error`，调用方照旧翻成 -32002——**一条既有行为都没改**。
///
/// 放在 `runtime::config` 而不是各写一份：`agent::config` 只是借用这套机制，schema 与
/// 建议用的字段表留在各自文件里（见 `agent_known_fields`）。
pub(crate) fn deserialize_with_warnings<T, F>(
    source: &Path,
    raw: &str,
    known_fields: F,
) -> Result<T, serde_json::Error>
where
    T: serde::de::DeserializeOwned,
    F: Fn(&str) -> &'static [&'static str],
{
    let mut ignored: Vec<IgnoredField> = Vec::new();
    let mut deserializer = serde_json::Deserializer::from_str(raw);
    let parsed: T =
        serde_ignored::deserialize(&mut deserializer, |path: serde_ignored::Path<'_>| {
            let Some(field) = ignored_map_key(&path) else {
                return;
            };
            // 产品决定：`_` 开头是用户备注（JSON 没注释语法），静默放过。
            if field.starts_with('_') {
                return;
            }
            let rendered = render_path(&path);
            let suggestion = closest_known_field(field, known_fields(&rendered));
            ignored.push(IgnoredField {
                path: rendered,
                suggestion,
            });
        })?;
    // `serde_ignored` 拿走了 `serde_json::from_str` 自带的"文档后面不许有多余内容"检查，
    // 这里补回来：否则 `{"bots":[]} 垃圾` 会从报错变成静默通过。
    deserializer.end()?;
    warn_ignored_fields(source, ignored);
    Ok(parsed)
}

/// 被忽略的键一定是 `Path::Map` 的 key（数组下标不是键）。
///
/// 返回的 `&str` 借的是 `path` 自己（`Path::Map.key` 是 `String`，由 `Path` 持有），
/// 不是 `Path<'a>` 里那个 `'a`，所以生命周期必须绑在 `&Path` 上而不是 `'a` 上。
fn ignored_map_key<'p>(path: &'p serde_ignored::Path<'_>) -> Option<&'p str> {
    match path {
        serde_ignored::Path::Map { key, .. } => Some(key.as_str()),
        _ => None,
    }
}

/// 把 [`serde_ignored::Path`] 渲染成用户能对着文件找的写法：`bots[0].clientSecert`。
///
/// 不用它自带的 `Display`：那个把数组下标也用 `.` 连起来（`bots.0.clientSecert`），
/// 用户会以为 key 里真有个点，反而更难定位。
fn render_path(path: &serde_ignored::Path<'_>) -> String {
    match path {
        serde_ignored::Path::Root => String::new(),
        serde_ignored::Path::Seq { parent, index } => {
            format!("{}[{index}]", render_path(parent))
        }
        serde_ignored::Path::Map { parent, key } => match *parent {
            serde_ignored::Path::Root => key.clone(),
            other => format!("{}.{key}", render_path(other)),
        },
        serde_ignored::Path::Some { parent }
        | serde_ignored::Path::NewtypeStruct { parent }
        | serde_ignored::Path::NewtypeVariant { parent } => render_path(parent),
    }
}

/// 去重后把每条被忽略的键打成一条 warn。
fn warn_ignored_fields(source: &Path, ignored: Vec<IgnoredField>) {
    if ignored.is_empty() {
        return;
    }
    let warned = WARNED_UNKNOWN_FIELDS.get_or_init(|| Mutex::new(HashSet::new()));
    let fresh: Vec<IgnoredField> = {
        let mut guard = match warned.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        ignored
            .into_iter()
            .filter(|field| {
                // `\u{1}` 分隔：Windows/POSIX 路径与 JSON 键名里都不可能出现它。
                guard.insert(format!("{}\u{1}{}", source.display(), field.path))
            })
            .collect()
    };
    for field in fresh {
        match field.suggestion {
            Some(suggestion) => tracing::warn!(
                "{} 里有未知字段 `{}`（已忽略，解析继续）：你是不是想写 `{}`？",
                source.display(),
                field.path,
                suggestion
            ),
            None => tracing::warn!(
                "{} 里有未知字段 `{}`（已忽略，解析继续，没有相近的已知字段）",
                source.display(),
                field.path
            ),
        }
    }
}

/// 近似建议：编辑距离 ≤ [`MAX_SUGGESTION_DISTANCE`]，或已知字段是未知键的前缀
/// （`clientSecret` 之于 `clientSecretTypo`）。两条都不满足就返回 `None`。
///
/// **宁可不猜，也不乱猜**：键名都很短（`url` / `id` / `name` 互相只差两三个字符），
/// 阈值放宽到 3 就会开始"建议"用户根本没打算写的字段，比不提示更误导。
///
/// 大小写不敏感（`baseURL` → `baseUrl` 的距离是 0）：写错大小写是最常见的一类 typo。
fn closest_known_field(field: &str, candidates: &[&'static str]) -> Option<&'static str> {
    let needle = field.to_ascii_lowercase();
    let mut best: Option<((usize, usize), &'static str)> = None;
    for &candidate in candidates {
        let lowered = candidate.to_ascii_lowercase();
        let is_prefix = lowered.len() < needle.len() && needle.starts_with(&lowered);
        let distance = edit_distance(&lowered, &needle);
        if !is_prefix && distance > MAX_SUGGESTION_DISTANCE {
            continue;
        }
        // 排序键：距离优先，同距离时前缀命中优先；完全同分则保留字段表里的先后顺序。
        let rank = (distance, usize::from(!is_prefix));
        if best.is_none_or(|(best_rank, _)| rank < best_rank) {
            best = Some((rank, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// 标准 Levenshtein 距离（按 `char` 算，键名里可能有非 ASCII 字符）。
fn edit_distance(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    if left.is_empty() {
        return right.len();
    }
    if right.is_empty() {
        return left.len();
    }
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current: Vec<usize> = vec![0; right.len() + 1];
    for (row, left_char) in left.iter().enumerate() {
        current[0] = row + 1;
        for (column, right_char) in right.iter().enumerate() {
            let substitute = previous[column] + usize::from(left_char != right_char);
            current[column + 1] = substitute
                .min(previous[column + 1] + 1)
                .min(current[column] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()]
}
