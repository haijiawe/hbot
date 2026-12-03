// 猜成语：4 字成语猜谜，最多 8 次。
//
// 状态按会话隔离，10 分钟没猜完自动过期；题库是 20 个常见成语，
// 不是完整成语词典。回答只提示“正确位置的字数”，不直接泄题。
import { reply, type FeatureModule } from 'hbot';

const MAX_TRIES = 8;
const TTL_MS = 10 * 60 * 1000;
const IDIOMS = [
  '一马当先',
  '画蛇添足',
  '守株待兔',
  '掩耳盗铃',
  '亡羊补牢',
  '井底之蛙',
  '狐假虎威',
  '对牛弹琴',
  '刻舟求剑',
  '自相矛盾',
  '滥竽充数',
  '杯弓蛇影',
  '塞翁失马',
  '愚公移山',
  '精卫填海',
  '卧薪尝胆',
  '破釜沉舟',
  '纸上谈兵',
  '望梅止渴',
  '四面楚歌',
] as const;

interface Game {
  target: string;
  tries: number;
}

function keyOf(ctx: { conversationId: string }): string {
  return 'idiom:' + ctx.conversationId;
}

function isGame(value: unknown): value is Game {
  if (value === null || typeof value !== 'object') return false;
  const game = value as Partial<Game>;
  return (
    typeof game.target === 'string' &&
    Array.from(game.target).length === 4 &&
    typeof game.tries === 'number' &&
    Number.isInteger(game.tries) &&
    game.tries >= 0 &&
    game.tries < MAX_TRIES
  );
}

function hintOf(game: Game): string {
  const chars = Array.from(game.target);
  return '第一个字是「' + (chars[0] ?? '?') + '」，共 ' + chars.length + ' 个字。';
}

function correctPositions(guess: string, target: string): number {
  const left = Array.from(guess);
  const right = Array.from(target);
  let count = 0;
  for (let index = 0; index < right.length; index += 1) {
    if (left[index] === right[index]) count += 1;
  }
  return count;
}

export const handouFeature: FeatureModule = {
  id: 'handou',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = keyOf(ctx);

    if (name === '结束猜成语') {
      const existed = await ctx.kv.delete(key);
      reply(existed ? '这局猜成语已结束。' : '本会话还没有进行中的猜成语。');
      return;
    }

    if (args === '') {
      const existing = await ctx.kv.get(key);
      if (isGame(existing)) {
        reply(
          '本局还在进行：' +
            hintOf(existing) +
            '\n已猜 ' +
            existing.tries +
            ' 次，还剩 ' +
            (MAX_TRIES - existing.tries) +
            ' 次。',
        );
        return;
      }
      const target = IDIOMS[Math.floor(Math.random() * IDIOMS.length)] ?? '一马当先';
      await ctx.kv.set(key, { target, tries: 0 }, { ttlMs: TTL_MS });
      reply(
        '猜成语开始：' +
          hintOf({ target, tries: 0 }) +
          '\n最多猜 ' +
          MAX_TRIES +
          ' 次。发 /猜成语 一马当先。',
      );
      return;
    }

    const existing = await ctx.kv.get(key);
    if (!isGame(existing)) {
      reply('本会话还没有猜成语。先发 /猜成语 开一局。');
      return;
    }

    const guess = args;
    if (Array.from(guess).length !== 4) {
      reply('用法：/猜成语 一马当先。必须是一个 4 字成语。');
      return;
    }

    if (guess === existing.target) {
      await ctx.kv.delete(key);
      reply('猜中了！答案就是「' + existing.target + '」，你用了 ' + (existing.tries + 1) + ' 次。');
      return;
    }

    existing.tries += 1;
    if (existing.tries >= MAX_TRIES) {
      await ctx.kv.delete(key);
      reply(
        '次数用完了，答案是「' +
          existing.target +
          '」。发 /猜成语 再来一局。',
      );
      return;
    }

    const same = correctPositions(guess, existing.target);
    await ctx.kv.set(key, existing, { ttlMs: TTL_MS });
    reply(
      '不对，' +
        (same === 0 ? '没有一个字在正确位置' : '有 ' + same + ' 个字在正确位置') +
        '。还剩 ' +
        (MAX_TRIES - existing.tries) +
        ' 次。\n' +
        hintOf(existing),
    );
  },
};

export default handouFeature;
