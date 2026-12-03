// 猜单词：5 个字母、6 次机会，状态按“会话 + 发送者”隔离。
//
// 这是 Wordle 的文本版：`/猜单词` 开局，`/猜词 crane` 猜一次。
// 状态存 KV `wordle:<conversationId>:<senderId>`，30 分钟没猜完自动过期。
// 不发送图片、不访问网络；词表是内置的常见 5 字母英文词。
import { reply, type FeatureModule } from 'hbot';

const WORD_LENGTH = 5;
const MAX_TRIES = 6;
const TTL_MS = 30 * 60 * 1000;
const WORDS = [
  'crane',
  'slate',
  'adieu',
  'piano',
  'house',
  'light',
  'water',
  'plant',
  'stone',
  'cloud',
  'music',
  'dream',
  'brave',
  'peace',
  'smile',
  'heart',
  'world',
  'flame',
  'green',
  'ocean',
  'tiger',
  'lemon',
  'sugar',
  'happy',
  'quiet',
  'night',
  'river',
  'bread',
  'apple',
  'chair',
  'table',
  'beach',
] as const;

interface Game {
  target: string;
  guesses: string[];
}

function keyOf(ctx: { conversationId: string; senderId: string }): string {
  return 'wordle:' + ctx.conversationId + ':' + ctx.senderId;
}

function isGame(value: unknown): value is Game {
  if (value === null || typeof value !== 'object') return false;
  const game = value as Partial<Game>;
  return (
    typeof game.target === 'string' &&
    game.target.length === WORD_LENGTH &&
    Array.isArray(game.guesses) &&
    game.guesses.every((guess) => typeof guess === 'string' && /^[a-z]{5}$/.test(guess))
  );
}

function score(guess: string, target: string): string {
  const marks = Array<string>(WORD_LENGTH).fill('⬜');
  const remaining: Record<string, number> = {};
  for (const letter of target) {
    remaining[letter] = (remaining[letter] ?? 0) + 1;
  }
  for (let index = 0; index < WORD_LENGTH; index += 1) {
    if (guess[index] === target[index]) {
      marks[index] = '🟩';
      const letter = target[index];
      if (letter !== undefined) remaining[letter] = (remaining[letter] ?? 1) - 1;
    }
  }
  for (let index = 0; index < WORD_LENGTH; index += 1) {
    if (marks[index] !== '⬜') continue;
    const letter = guess[index];
    if (letter !== undefined && (remaining[letter] ?? 0) > 0) {
      marks[index] = '🟨';
      remaining[letter] = (remaining[letter] ?? 1) - 1;
    }
  }
  return marks.join('');
}

function board(game: Game): string {
  return game.guesses
    .map((guess, index) => index + 1 + '. ' + guess.toUpperCase() + ' ' + score(guess, game.target))
    .join('\n');
}

function startReply(): string {
  return (
    '猜单词开始：我想了一个 ' +
    WORD_LENGTH +
    ' 个字母的英文单词，最多猜 ' +
    MAX_TRIES +
    ' 次。\n发 /猜词 crane（小写 5 个字母）。\n🟩 位置对，🟨 字母对但位置不对，⬜ 没有这个字母。'
  );
}

function normalizeGuess(text: string): string | null {
  const guess = text.trim().toLowerCase();
  return /^[a-z]{5}$/.test(guess) ? guess : null;
}

export const wordleFeature: FeatureModule = {
  id: 'wordle',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = keyOf(ctx);

    if (name === '结束猜词') {
      const existed = await ctx.kv.delete(key);
      reply(existed ? '这局猜单词已结束。' : '本会话还没有进行中的猜单词。');
      return;
    }

    if (name === '猜单词' || (name === 'wordle' && args === '')) {
      const existing = await ctx.kv.get(key);
      if (existing !== null) {
        if (isGame(existing)) {
          reply('本局还在进行：\n' + board(existing) + '\n还剩 ' + (MAX_TRIES - existing.guesses.length) + ' 次。');
          return;
        }
        await ctx.kv.delete(key);
      }
      const target = WORDS[Math.floor(Math.random() * WORDS.length)] ?? 'crane';
      await ctx.kv.set(key, { target, guesses: [] }, { ttlMs: TTL_MS });
      reply(startReply());
      return;
    }

    const guess = normalizeGuess(args);
    if (guess === null) {
      reply('用法：/猜词 crane。必须是 5 个小写英文字母。');
      return;
    }

    const stored = await ctx.kv.get(key);
    if (stored === null) {
      reply('本会话还没有猜单词。先发 /猜单词 开一局。');
      return;
    }
    if (!isGame(stored)) {
      await ctx.kv.delete(key);
      reply('这局状态坏了，已经作废。发 /猜单词 重新开始。');
      return;
    }
    const game = stored;
    if (game.guesses.includes(guess)) {
      reply('「' + guess.toUpperCase() + '」已经猜过了，换一个。');
      return;
    }

    game.guesses.push(guess);
    const currentBoard = board(game);

    if (guess === game.target) {
      await ctx.kv.delete(key);
      reply('猜中了！答案就是 ' + game.target.toUpperCase() + '，你用了 ' + game.guesses.length + ' 次。\n' + currentBoard);
      return;
    }
    if (game.guesses.length >= MAX_TRIES) {
      await ctx.kv.delete(key);
      reply('次数用完了，答案是 ' + game.target.toUpperCase() + '。\n' + currentBoard + '\n发 /猜单词 再来一局。');
      return;
    }

    await ctx.kv.set(key, game, { ttlMs: TTL_MS });
    reply(currentBoard + '\n还剩 ' + (MAX_TRIES - game.guesses.length) + ' 次。');
  },
};

export default wordleFeature;
