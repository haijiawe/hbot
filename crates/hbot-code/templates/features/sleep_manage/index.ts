// 睡眠管理：记录一次“晚安”，第二天“早安”算时长。
//
// 当前睡眠只保存最近一次；另存最近 7 次已结算时长，用来显示平均。
// 不做定时提醒，也不做跨群共享；日期按 UTC+8 切，和签到/运势保持一致。
import { reply, type FeatureModule } from 'hbot';

const DAY_OFFSET_MS = 8 * 60 * 60 * 1000;
const TTL_MS = 2 * 24 * 60 * 60 * 1000;
const HISTORY_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const HISTORY_MAX = 7;

interface SleepRecord {
  bedAt: number;
  day: string;
}

interface SleepHistoryEntry {
  minutes: number;
  day: string;
}

interface SleepContext {
  conversationId: string;
  senderId: string;
  kv: {
    get(key: string): Promise<unknown>;
    set(key: string, value: unknown, options?: { ttlMs?: number }): Promise<unknown>;
  };
}

function dayKey(receivedAt: number): string {
  const shifted = new Date(receivedAt + DAY_OFFSET_MS);
  return (
    shifted.getUTCFullYear() + '-' + (shifted.getUTCMonth() + 1) + '-' + shifted.getUTCDate()
  );
}

function timeOf(receivedAt: number): string {
  const shifted = new Date(receivedAt + DAY_OFFSET_MS);
  const hours = String(shifted.getUTCHours());
  const minutes = String(shifted.getUTCMinutes());
  return (hours.length === 1 ? '0' + hours : hours) + ':' + (minutes.length === 1 ? '0' + minutes : minutes);
}

function keyOf(ctx: { conversationId: string; senderId: string }): string {
  return 'sleep:' + ctx.conversationId + ':' + ctx.senderId;
}

function historyKeyOf(ctx: { conversationId: string; senderId: string }): string {
  return 'sleep-history:' + ctx.conversationId + ':' + ctx.senderId;
}

function isRecord(value: unknown): value is SleepRecord {
  if (value === null || typeof value !== 'object') return false;
  const record = value as Partial<SleepRecord>;
  return (
    typeof record.bedAt === 'number' &&
    Number.isFinite(record.bedAt) &&
    typeof record.day === 'string'
  );
}

function isHistoryEntry(value: unknown): value is SleepHistoryEntry {
  if (value === null || typeof value !== 'object') return false;
  const entry = value as Partial<SleepHistoryEntry>;
  return (
    typeof entry.minutes === 'number' &&
    Number.isFinite(entry.minutes) &&
    entry.minutes >= 0 &&
    typeof entry.day === 'string'
  );
}

function formatDuration(ms: number): string {
  const minutes = Math.max(0, Math.floor(ms / 60000));
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return hours > 0 ? hours + ' 小时 ' + rest + ' 分钟' : rest + ' 分钟';
}

function averageText(entries: SleepHistoryEntry[]): string {
  if (entries.length === 0) return '';
  const total = entries.reduce((sum, entry) => sum + entry.minutes, 0);
  const average = Math.round(total / entries.length);
  return '最近 ' + entries.length + ' 次平均 ' + formatDuration(average * 60000) + '。';
}

async function loadHistory(ctx: SleepContext): Promise<SleepHistoryEntry[]> {
  const value = await ctx.kv.get(historyKeyOf(ctx));
  if (value === null || typeof value !== 'object') return [];
  const entries = (value as { entries?: unknown }).entries;
  if (!Array.isArray(entries)) return [];
  return entries.filter(isHistoryEntry).slice(-HISTORY_MAX);
}

async function saveHistory(ctx: SleepContext, entries: SleepHistoryEntry[]): Promise<void> {
  await ctx.kv.set(historyKeyOf(ctx), { entries }, { ttlMs: HISTORY_TTL_MS });
}

export const sleepManageFeature: FeatureModule = {
  id: 'sleep_manage',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const key = keyOf(ctx);

    if (name === '晚安') {
      const existing = await ctx.kv.get(key);
      if (isRecord(existing) && existing.day === dayKey(ctx.receivedAt)) {
        reply('今天已经记录过晚安了。');
        return;
      }
      await ctx.kv.set(
        key,
        { bedAt: ctx.receivedAt, day: dayKey(ctx.receivedAt) },
        { ttlMs: TTL_MS },
      );
      reply('晚安，已记录。明天发 /早安 看这觉睡了多久。');
      return;
    }

    if (name === '早安') {
      const existing = await ctx.kv.get(key);
      if (!isRecord(existing)) {
        const history = await loadHistory(ctx);
        reply(
          '还没有晚安记录。发 /晚安 再睡。' +
            (history.length > 0 ? ' ' + averageText(history) : ''),
        );
        return;
      }
      await ctx.kv.delete(key);
      const duration = ctx.receivedAt - existing.bedAt;
      if (duration < 0) {
        reply('时间对不上，这条睡眠记录已作废。');
        return;
      }
      const history = [
        ...(await loadHistory(ctx)),
        { minutes: Math.floor(duration / 60000), day: existing.day },
      ].slice(-HISTORY_MAX);
      await saveHistory(ctx, history);
      reply(
        '早安。昨晚从 ' +
          timeOf(existing.bedAt) +
          ' 睡到现在，共 ' +
          formatDuration(duration) +
          '。' +
          averageText(history),
      );
      return;
    }

    const existing = await ctx.kv.get(key);
    const history = await loadHistory(ctx);
    if (!isRecord(existing)) {
      reply(
        '还没有睡眠记录。发 /晚安 开始记录，第二天发 /早安 结算。' +
          (history.length > 0 ? ' ' + averageText(history) : ''),
      );
      return;
    }
    reply(
      '上次晚安：' +
        timeOf(existing.bedAt) +
        '（' +
        existing.day +
        '），已经 ' +
        formatDuration(ctx.receivedAt - existing.bedAt) +
        '。' +
        averageText(history),
    );
  },
};

export default sleepManageFeature;
