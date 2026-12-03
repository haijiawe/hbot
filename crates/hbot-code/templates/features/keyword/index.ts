// 关键词回复：没有命令也能工作的功能包，演示「本会话配置 + 普通消息拦截」。
//
// 配置是 JSON:
//   { "replies": [{ "match": "开门", "reply": "门开了", "exact": false }] }
// 默认空规则 = 不回复任何消息。`/关键词` 只做只读展示，改规则走会话面板。
import { reply, type FeatureModule } from 'hbot';

interface KeywordRule {
  match: string;
  reply: string;
  exact?: boolean;
}

function rulesOf(config: unknown): KeywordRule[] {
  if (config === null || typeof config !== 'object') return [];
  const raw = (config as { replies?: unknown }).replies;
  if (!Array.isArray(raw)) return [];
  const rules: KeywordRule[] = [];
  for (const item of raw.slice(0, 50)) {
    if (item === null || typeof item !== 'object') continue;
    const value = item as { match?: unknown; reply?: unknown; exact?: unknown };
    if (typeof value.match !== 'string' || value.match.trim() === '') continue;
    if (typeof value.reply !== 'string' || value.reply.trim() === '') continue;
    rules.push({
      match: value.match.trim(),
      reply: value.reply,
      exact: value.exact === true,
    });
  }
  return rules;
}

export const keywordFeature: FeatureModule = {
  id: 'keyword',
  async onMessage(ctx) {
    const rules = rulesOf(ctx.feature.config('keyword'));
    if (ctx.command?.name === '关键词' || ctx.command?.name === 'keywords') {
      if (rules.length === 0) {
        reply('本会话还没有关键词规则。在会话面板的「功能包 → 关键词回复」里配置 replies。');
        return;
      }
      const lines = rules.map(
        (rule) => '  ' + (rule.exact ? '精确 ' : '包含 ') + '「' + rule.match + '」→ ' + rule.reply,
      );
      reply('本会话关键词规则：\n' + lines.join('\n'));
      return;
    }

    const text = (ctx.text ?? '').trim();
    if (text.length === 0 || text.startsWith('/')) return;
    const hit = rules.find((rule) => (rule.exact ? text === rule.match : text.includes(rule.match)));
    if (hit) reply(hit.reply);
  },
};

export default keywordFeature;
