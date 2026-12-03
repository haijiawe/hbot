// 漂流瓶：本会话内的文本投递与随机捞取。
//
// 不保存发送者，捞到的人只看到内容，不暴露“是谁扔的”。
// 每个瓶子 7 天过期；只支持文本，不支持图片/语音。
import { reply, type FeatureModule } from 'hbot';

const DAY_MS = 24 * 60 * 60 * 1000;
const TTL_MS = 7 * DAY_MS;
const MAX_TEXT = 200;
const MAX_ATTEMPTS = 3;

interface Bottle {
  text: string;
  at: number;
}

function prefixOf(ctx: { conversationId: string }): string {
  return 'bottle:' + ctx.conversationId + ':';
}

function newKey(): string {
  return Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 10);
}

function isBottle(value: unknown): value is Bottle {
  if (value === null || typeof value !== 'object') return false;
  const bottle = value as Partial<Bottle>;
  return typeof bottle.text === 'string' && bottle.text !== '' && typeof bottle.at === 'number';
}

export const driftBottleFeature: FeatureModule = {
  id: 'drift_bottle',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const prefix = prefixOf(ctx);

    if (name === '扔漂流瓶') {
      if (args === '') {
        reply('用法：/扔漂流瓶 想说的话。最多 ' + MAX_TEXT + ' 个字。');
        return;
      }
      if (Array.from(args).length > MAX_TEXT) {
        reply('漂流瓶最多 ' + MAX_TEXT + ' 个字，这条太长了。');
        return;
      }
      await ctx.kv.set(
        prefix + newKey(),
        { text: args, at: ctx.receivedAt },
        { ttlMs: TTL_MS },
      );
      reply('漂流瓶已扔进海里。发 /捞漂流瓶 看看谁捡到。');
      return;
    }

    if (name === '捞漂流瓶') {
      const keys = await ctx.kv.list(prefix);
      if (keys.length === 0) {
        reply('海里还没有漂流瓶。发 /扔漂流瓶 想说的话 扔一个。');
        return;
      }
      for (let attempt = 0; attempt < MAX_ATTEMPTS; attempt += 1) {
        const key = keys[Math.floor(Math.random() * keys.length)];
        if (key === undefined) break;
        const value = await ctx.kv.get(key);
        if (value === null || !isBottle(value)) {
          await ctx.kv.delete(key);
          continue;
        }
        await ctx.kv.delete(key);
        reply('捞到一个漂流瓶：\n' + value.text + '\n——来自一位群友');
        return;
      }
      reply('海里的漂流瓶都过期了，再等等。');
      return;
    }

    const keys = await ctx.kv.list(prefix);
    reply('本会话海里还有 ' + keys.length + ' 个漂流瓶。发 /捞漂流瓶 捞一个。');
  },
};

export default driftBottleFeature;
