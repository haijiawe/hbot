// 客服与知识库：FAQ、工单、转人工、工作时间与联系方式。
//
// 这是 `support-kb` preset 的核心包。纯文本消息先查内置 FAQ；没有命中时，
// 若项目声明了 `capabilities.ai` 就让模型基于最近几条历史回答，否则给兜底话术。
// 工单只落在本会话 KV，不假装已经同步到外部工单系统。
import { reply, type FeatureModule } from 'hbot';

const TICKET_TTL_MS = 7 * 24 * 60 * 60 * 1000;
const MAX_QUESTION_CHARS = 800;

interface Faq {
  keys: string[];
  answer: string;
}

interface KbEntry {
  question: string;
  answer: string;
}

interface TicketRow {
  id: string;
  reason: string;
  sender: string;
  status: 'open' | 'claimed' | 'closed';
  at: number;
}

const FAQS: Faq[] = [
  { keys: ['营业', '工作时间', '几点'], answer: '工作时间以 /工作时间 的配置为准；非工作时间可以先留言，我们会在下一个工作日处理。' },
  { keys: ['退款', '退货'], answer: '退款需要订单号。请发 /反馈 订单号和问题，我们会建工单跟进。' },
  { keys: ['发票'], answer: '发票问题请发 /反馈 发票抬头和订单号；电子发票通常在工作日处理。' },
  { keys: ['密码', '登录', '验证码'], answer: '请不要在群里发密码或验证码。账号问题请私聊管理员，或发 /转人工。' },
  { keys: ['人工', '客服'], answer: '需要人工处理时发 /转人工，我会记录工单并交给值班管理员。' },
  { keys: ['价格', '报价', '费用'], answer: '价格以正式报价单为准；发 /反馈 说明需求，我们会让商务跟进。' },
];

function textOf(config: unknown, key: string, fallback: string): string {
  if (config === null || typeof config !== 'object') return fallback;
  const raw = (config as Record<string, unknown>)[key];
  return typeof raw === 'string' && raw.trim().length > 0 ? raw.trim() : fallback;
}

function ticketId(now: number): string {
  return 'T' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 6).toUpperCase();
}

function findFaq(text: string): Faq | null {
  const lower = text.toLowerCase();
  for (const faq of FAQS) {
    if (faq.keys.some((key) => lower.includes(key.toLowerCase()))) return faq;
  }
  return null;
}

function customAnswer(value: unknown, text: string): string | null {
  if (!Array.isArray(value)) return null;
  const query = text.trim().toLowerCase();
  if (query.length === 0) return null;
  let best: KbEntry | null = null;
  for (const row of value) {
    if (row === null || typeof row !== 'object') continue;
    const item = row as Partial<KbEntry>;
    if (typeof item.question !== 'string' || typeof item.answer !== 'string') continue;
    const question = item.question.toLowerCase();
    if (query.includes(question) || question.includes(query)) {
      if (best === null || item.question.length > best.question.length) {
        best = { question: item.question, answer: item.answer };
      }
    }
  }
  return best === null ? null : best.answer;
}

function ticketRowsOf(value: unknown): TicketRow[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is TicketRow => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<TicketRow>;
    return (
      typeof item.id === 'string' &&
      typeof item.reason === 'string' &&
      typeof item.sender === 'string' &&
      (item.status === 'open' || item.status === 'claimed' || item.status === 'closed') &&
      typeof item.at === 'number'
    );
  });
}

function objectOf(value: unknown): Record<string, unknown> | null {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return null;
  return value as Record<string, unknown>;
}

export const supportFeature: FeatureModule = {
  id: 'support',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const config = ctx.feature.config('support');
    const handoffKey = 'handoff:' + ctx.conversationId;
    const ticketKey = 'ticket:' + ctx.conversationId;
    const ticketsKey = 'tickets:' + ctx.conversationId;

    async function openTicket(reason: string): Promise<void> {
      const id = ticketId(ctx.receivedAt);
      const row: TicketRow = {
        id,
        reason,
        sender: ctx.senderId,
        status: 'open',
        at: ctx.receivedAt,
      };
      const rows = ticketRowsOf(await ctx.kv.get(ticketsKey));
      rows.push(row);
      await ctx.kv.set(ticketsKey, rows.slice(-100), { ttlMs: TICKET_TTL_MS });
      await ctx.kv.set(ticketKey, row, { ttlMs: TICKET_TTL_MS });
      await ctx.kv.set(handoffKey, { id, at: ctx.receivedAt }, { ttlMs: TICKET_TTL_MS });
      reply('已记录工单 ' + id + '，值班管理员会跟进。处理完可发 /结束人工。');
    }

    if (name === '工作时间') {
      reply('工作时间：' + textOf(config, 'hours', '工作日 09:00–18:00') + '。');
      return;
    }

    if (name === '联系') {
      reply(textOf(config, 'contact', '请先发 /反馈 留言，管理员会在工作时间内回复。'));
      return;
    }

    if (name === '反馈' || name === '转人工') {
      const reason = (ctx.command?.args ?? '').trim().slice(0, MAX_QUESTION_CHARS);
      await openTicket(reason.length > 0 ? reason : name);
      return;
    }

    if (name === '结束人工') {
      const rows = ticketRowsOf(await ctx.kv.get(ticketsKey)).map((row) =>
        row.status === 'closed' ? row : { ...row, status: 'closed' as const },
      );
      if (rows.length > 0) {
        await ctx.kv.set(ticketsKey, rows.slice(-100), { ttlMs: TICKET_TTL_MS });
      }
      // 保留主记录供工坊查看，不把“已结束”做成一条消失的工单。
      const current = objectOf(await ctx.kv.get(ticketKey));
      if (current !== null) {
        await ctx.kv.set(
          ticketKey,
          { ...current, status: 'closed', closedAt: ctx.receivedAt },
          { ttlMs: TICKET_TTL_MS },
        );
      }
      await ctx.kv.delete(handoffKey);
      reply('已结束本次人工会话。如果问题还在，随时发 /转人工。');
      return;
    }

    if (await ctx.kv.get(handoffKey)) return;

    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;

    const custom = customAnswer(await ctx.kv.get('kb:' + ctx.conversationId), text);
    if (custom !== null) {
      reply(custom);
      return;
    }

    const faq = findFaq(text);
    if (faq !== null) {
      reply(faq.answer);
      return;
    }

    try {
      const history = await ctx.history(6);
      const context = history
        .filter((row) => row.text.trim().length > 0)
        .map((row) => (row.direction === 'inbound' ? '用户：' : '客服：') + row.text.trim())
        .join('\n');
      const result = await ctx.ai.complete({
        system:
          '你是客服值班助手。只根据已知信息回答；不确定就建议用户发 /转人工。' +
          '不要承诺未确认的时效，不要索要密码、验证码或完整证件号。',
        prompt: (context.length > 0 ? '最近对话：\n' + context + '\n\n' : '') + '用户问题：' + text,
        maxTokens: 512,
        temperature: 0.2,
      });
      const answer = result.text.trim();
      reply(answer.length > 0 ? answer : '我暂时没有查到，发 /转人工 可以记录工单。');
    } catch (error) {
      ctx.log('客服 AI 回答失败：' + String(error));
      reply('我暂时没有查到，发 /转人工 可以记录工单，管理员会跟进。');
    }
  },
};

export default supportFeature;
