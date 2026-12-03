// 打断复读：没有命令，按“会话”记住上一条普通消息。
//
// 同一会话连续第 3 条相同文本时提醒一次，然后清掉记录；不按用户隔离，
// 因为复读通常是群里多人接同一句。命令消息直接跳过，避免把 /签到 当复读。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 10 * 60 * 1000;
const THRESHOLD = 3;

interface RepeatState {
  text: string;
  count: number;
}

function normalize(text: string): string {
  return text.trim().toLowerCase().replace(/\s+/g, ' ');
}

function isRepeatState(value: unknown): value is RepeatState {
  if (value === null || typeof value !== 'object') return false;
  const state = value as Partial<RepeatState>;
  return (
    typeof state.text === 'string' &&
    typeof state.count === 'number' &&
    Number.isInteger(state.count) &&
    state.count >= 1
  );
}

export const breakrepeatFeature: FeatureModule = {
  id: 'breakrepeat',
  async onMessage(ctx) {
    const raw = (ctx.text ?? '').trim();
    if (raw === '' || raw.startsWith('/')) return;

    const text = normalize(raw);
    const key = 'repeat:' + ctx.conversationId;
    const stored = await ctx.kv.get(key);
    const count = isRepeatState(stored) && stored.text === text ? stored.count + 1 : 1;

    if (count >= THRESHOLD) {
      await ctx.kv.delete(key);
      reply('别复读了，换个话题。');
      return;
    }

    await ctx.kv.set(key, { text, count }, { ttlMs: TTL_MS });
  },
};

export default breakrepeatFeature;
