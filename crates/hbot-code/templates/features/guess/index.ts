// 猜数字：演示「会话级状态 + 多轮游戏 + TTL」。
//
// `/猜数字` 开一局，`/猜 42` 猜一次；目标 1–100，最多 8 次。
// 一局状态存在 KV `guess:<conversationId>`，10 分钟没猜完自动过期。
import { reply, type FeatureModule } from 'hbot';

const MIN = 1;
const MAX = 100;
const MAX_TRIES = 8;
const TTL_MS = 10 * 60 * 1000;

interface Game {
  target: number;
  tries: number;
}

function keyOf(ctx: { conversationId: string }): string {
  return 'guess:' + ctx.conversationId;
}

function parseNumber(text: string): number | null {
  if (!/^\d{1,3}$/.test(text.trim())) return null;
  const value = Number(text.trim());
  return Number.isInteger(value) ? value : null;
}

export const guessFeature: FeatureModule = {
  id: 'guess',
  async onMessage(ctx) {
    const key = keyOf(ctx);
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();

    if (name === '猜数字') {
      await ctx.kv.set(
        key,
        { target: Math.floor(Math.random() * (MAX - MIN + 1)) + MIN, tries: 0 },
        { ttlMs: TTL_MS },
      );
      reply('猜数字开始：我想了一个 ' + MIN + '–' + MAX + ' 的数字，最多猜 ' + MAX_TRIES + ' 次。发 /猜 42。');
      return;
    }

    const game = await ctx.kv.get(key);
    if (game === null || typeof game !== 'object') {
      reply('本会话还没有猜数字游戏。先发 /猜数字 开一局。');
      return;
    }
    const current = game as Game;
    if (!Number.isInteger(current.target) || !Number.isInteger(current.tries)) {
      await ctx.kv.delete(key);
      reply('这局状态坏了，已经作废。发 /猜数字 重新开始。');
      return;
    }

    const guess = parseNumber(args);
    if (guess === null || guess < MIN || guess > MAX) {
      reply('用法：/猜 42，数字范围 ' + MIN + '–' + MAX + '。');
      return;
    }

    current.tries += 1;
    if (guess === current.target) {
      await ctx.kv.delete(key);
      reply('猜中了！答案就是 ' + current.target + '，你用了 ' + current.tries + ' 次。');
      return;
    }
    if (current.tries >= MAX_TRIES) {
      await ctx.kv.delete(key);
      reply('次数用完了，答案是 ' + current.target + '。发 /猜数字 再来一局。');
      return;
    }

    await ctx.kv.set(key, current, { ttlMs: TTL_MS });
    reply(
      (guess < current.target ? '小了' : '大了') +
        '，还剩 ' +
        (MAX_TRIES - current.tries) +
        ' 次。',
    );
  },
};

export default guessFeature;
