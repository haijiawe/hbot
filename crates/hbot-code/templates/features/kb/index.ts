// 知识库管理：把 FAQ 从代码里搬到会话 KV，支持增删查。
//
// `support` 会优先读 `kb:<conversationId>`；没有自定义条目时仍用 `support`
// 内置的 6 条 FAQ。这里没有向量检索，只做关键词包含匹配；自定义条目最多 100 条。
import { reply, type FeatureModule } from 'hbot';

const MAX_ENTRIES = 100;
const MAX_QUESTION_CHARS = 120;
const MAX_ANSWER_CHARS = 800;
const TTL_MS = 30 * 24 * 60 * 60 * 1000;

interface KbEntry {
  question: string;
  answer: string;
}

const DEFAULT_ENTRIES: KbEntry[] = [
  { question: '工作时间', answer: '工作时间以 /工作时间 的配置为准；非工作时间可以先留言。' },
  { question: '退款退货', answer: '退款需要订单号，请发 /反馈 订单号和问题。' },
  { question: '发票', answer: '发票问题请发 /反馈 发票抬头和订单号。' },
  { question: '转人工', answer: '需要人工处理时发 /转人工，我会记录工单。' },
  { question: '价格报价', answer: '价格以正式报价单为准；发 /售前咨询 说明需求。' },
];

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function entriesOf(value: unknown): KbEntry[] | null {
  if (value === null || value === undefined) return null;
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is KbEntry => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<KbEntry>;
    return (
      typeof item.question === 'string' &&
      item.question.trim().length > 0 &&
      typeof item.answer === 'string' &&
      item.answer.trim().length > 0
    );
  });
}

function currentEntries(value: unknown): KbEntry[] {
  return entriesOf(value) ?? DEFAULT_ENTRIES;
}

function findEntry(entries: KbEntry[], text: string): KbEntry | null {
  const query = text.trim().toLowerCase();
  if (query.length === 0) return null;
  let best: KbEntry | null = null;
  for (const entry of entries) {
    const question = entry.question.toLowerCase();
    if (query.includes(question) || question.includes(query)) {
      if (best === null || entry.question.length > best.question.length) best = entry;
    }
  }
  return best;
}

export const kbFeature: FeatureModule = {
  id: 'kb',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const key = 'kb:' + ctx.conversationId;
    const stored = await ctx.kv.get(key);
    const entries = currentEntries(stored);
    const managers = managersOf(ctx.feature.config('kb'));
    const args = (ctx.command?.args ?? '').trim();

    if (name === '知识库') {
      const lines = entries.slice(0, 10).map((entry, index) => '  ' + (index + 1) + '. ' + entry.question);
      reply('知识库共 ' + entries.length + ' 条。\n' + lines.join('\n') + '\n发 /问知识 <关键词> 查询。');
      return;
    }

    if (name === '问知识') {
      if (args.length === 0) {
        reply('用法：/问知识 <关键词>。发 /知识库 看条目。');
        return;
      }
      const entry = findEntry(entries, args);
      reply(entry === null ? '知识库里没有匹配的条目。可以发 /转人工 记录工单。' : entry.answer);
      return;
    }

    if (name === '添加知识' || name === '删除知识') {
      if (!managers.includes(ctx.senderId)) {
        reply('只有配置在 kb.managers 里的知识库管理员可以修改条目。');
        return;
      }
    }

    if (name === '添加知识') {
      const separator = args.includes('|') ? '|' : args.includes('｜') ? '｜' : '';
      if (separator.length === 0) {
        reply('用法：/添加知识 <问题>|<答案>。');
        return;
      }
      const [questionRaw, ...answerParts] = args.split(separator);
      const question = (questionRaw ?? '').trim().slice(0, MAX_QUESTION_CHARS);
      const answer = answerParts.join(separator).trim().slice(0, MAX_ANSWER_CHARS);
      if (question.length === 0 || answer.length === 0) {
        reply('问题和答案都不能为空。用法：/添加知识 <问题>|<答案>。');
        return;
      }
      if (entries.length >= MAX_ENTRIES) {
        reply('知识库已到 ' + MAX_ENTRIES + ' 条上限，请先删除旧条目。');
        return;
      }
      const next = entries.filter((entry) => entry.question !== question);
      next.push({ question, answer });
      await ctx.kv.set(key, next, { ttlMs: TTL_MS });
      reply('已写入知识库：' + question + '。');
      return;
    }

    if (name === '删除知识') {
      if (entriesOf(stored) === null) {
        reply('当前使用的是内置 FAQ，没有可删除的自定义条目。先 /添加知识 建一条。');
        return;
      }
      const query = args.trim();
      if (query.length === 0) {
        reply('用法：/删除知识 <问题>。');
        return;
      }
      const next = entries.filter((entry) => entry.question !== query);
      if (next.length === entries.length) {
        reply('没有找到完全同名的问题：' + query + '。');
        return;
      }
      await ctx.kv.set(key, next, { ttlMs: TTL_MS });
      reply('已删除知识：' + query + '。');
    }
  },
};

export default kbFeature;
