// 多回复词库：keyword 的“一个匹配多条候选回复”版本。
//
// 配置:
//   { "entries": [
//       { "match": "早安", "replies": ["早", "早上好", "今天也要顺利"] },
//       { "match": "下班", "replies": ["辛苦了"], "exact": true }
//   ] }
// 默认关闭；开启后只处理普通消息，不抢 `/命令`。没有权重，命中后均匀随机。
import { reply, type FeatureModule } from 'hbot';

interface ThesaurusEntry {
  match: string;
  replies: string[];
  exact: boolean;
}

function entriesOf(config: unknown): ThesaurusEntry[] {
  if (config === null || typeof config !== 'object') return [];
  const raw = (config as { entries?: unknown }).entries;
  if (!Array.isArray(raw)) return [];

  const entries: ThesaurusEntry[] = [];
  for (const item of raw.slice(0, 50)) {
    if (item === null || typeof item !== 'object') continue;
    const value = item as { match?: unknown; replies?: unknown; exact?: unknown };
    if (typeof value.match !== 'string' || value.match.trim() === '') continue;
    if (!Array.isArray(value.replies)) continue;
    const replies = value.replies
      .filter((candidate): candidate is string => typeof candidate === 'string')
      .map((candidate) => candidate.trim())
      .filter((candidate) => candidate !== '')
      .slice(0, 10);
    if (replies.length === 0) continue;
    entries.push({
      match: value.match.trim(),
      replies,
      exact: value.exact === true,
    });
  }
  return entries;
}

export const thesaurusFeature: FeatureModule = {
  id: 'thesaurus',
  async onMessage(ctx) {
    const text = (ctx.text ?? '').trim();
    if (text === '' || text.startsWith('/')) return;

    const entries = entriesOf(ctx.feature.config('thesaurus'));
    const hit = entries.find((entry) => (entry.exact ? text === entry.match : text.includes(entry.match)));
    if (hit === undefined) return;

    const answer = hit.replies[Math.floor(Math.random() * hit.replies.length)];
    if (answer !== undefined) reply(answer);
  },
};

export default thesaurusFeature;
