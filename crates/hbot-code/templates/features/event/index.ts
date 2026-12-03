// 事件提醒：平台入群/退群事件当前没有进入 FeatureModule 的事件模型，所以这里
// 做“用户显式记录的事件”，按会话存 `ctx.kv`。这是可交付的本地实现，不假装能
// 收到平台事件。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

type Event = { id: number; date: string; text: string };

const KEY_PREFIX = 'event:list:';

async function load(ctx: MessageCtx): Promise<Event[]> {
  const raw = await ctx.kv.get(KEY_PREFIX + ctx.conversationId);
  return Array.isArray(raw) ? (raw as Event[]) : [];
}

async function save(ctx: MessageCtx, events: Event[]): Promise<void> {
  await ctx.kv.set(KEY_PREFIX + ctx.conversationId, events);
}

function today(receivedAt: number): string {
  const date = new Date(receivedAt + 8 * 60 * 60 * 1000);
  return (
    date.getUTCFullYear() +
    '-' +
    String(date.getUTCMonth() + 1).padStart(2, '0') +
    '-' +
    String(date.getUTCDate()).padStart(2, '0')
  );
}

function parseDate(text: string): number {
  const [year, month, day] = text.split('-').map(Number);
  return Date.UTC(year as number, (month as number) - 1, day as number);
}

function daysBetween(from: string, to: string): number {
  return Math.round((parseDate(to) - parseDate(from)) / 86_400_000);
}

function validDate(text: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) return false;
  const parsed = new Date(parseDate(text));
  if (Number.isNaN(parsed.getTime())) return false;
  const normalized =
    parsed.getUTCFullYear() +
    '-' +
    String(parsed.getUTCMonth() + 1).padStart(2, '0') +
    '-' +
    String(parsed.getUTCDate()).padStart(2, '0');
  return normalized === text;
}

export const eventFeature: FeatureModule = {
  id: 'event',
  async onMessage(ctx: MessageCtx) {
    const argument = (ctx.command?.args ?? '').trim();
    if (argument === '' || argument === '列表') {
      const events = (await load(ctx)).sort((left, right) => left.date.localeCompare(right.date));
      if (events.length === 0) {
        reply('还没有事件。用法：/事件 添加 2026-12-31 跨年');
        return;
      }
      const now = today(ctx.receivedAt);
      const lines = events.slice(0, 10).map((event) => {
        const days = daysBetween(now, event.date);
        const when = days === 0 ? '今天' : days > 0 ? '还有 ' + days + ' 天' : '已过 ' + -days + ' 天';
        return '#' + event.id + ' ' + event.date + ' ' + event.text + '（' + when + '）';
      });
      reply(lines.join('\n'));
      return;
    }

    if (argument.startsWith('添加 ')) {
      const rest = argument.slice(3).trim();
      const match = /^(\d{4}-\d{2}-\d{2})\s+(.+)$/.exec(rest);
      if (!match || !validDate(match[1] as string)) {
        reply('添加格式：/事件 添加 2026-12-31 跨年（日期必须是 YYYY-MM-DD）');
        return;
      }
      const text = (match[2] as string).trim().slice(0, 80);
      if (text === '') {
        reply('事件内容不能为空。');
        return;
      }
      const events = await load(ctx);
      if (events.length >= 50) {
        reply('这个会话最多记 50 条事件，先删几条。');
        return;
      }
      events.push({ id: Date.now(), date: match[1] as string, text });
      await save(ctx, events);
      reply('已记录：' + match[1] + ' ' + text);
      return;
    }

    if (argument.startsWith('删除 ')) {
      const id = Number.parseInt(argument.slice(3).trim(), 10);
      const events = await load(ctx);
      const next = events.filter((event) => event.id !== id);
      if (next.length === events.length) {
        reply('没有找到 #' + id + '。');
        return;
      }
      await save(ctx, next);
      reply('已删除 #' + id + '。');
      return;
    }

    reply('用法：/事件；/事件 添加 2026-12-31 跨年；/事件 删除 <id>');
  },
};

export default eventFeature;
