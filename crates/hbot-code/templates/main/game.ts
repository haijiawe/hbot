import type { MessageCtx } from 'hbot';
import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

// 文本猜数字：5 次机会，猜中按用了几次给分；没有实时、设备或外挂能力。
const GAME_TTL_MS = 60 * 60 * 1000;
const MAX_ATTEMPTS = 5;
const HELP = [
  '文本猜数字：我想一个 1-100 的整数，你有 5 次机会。',
  '可用命令：',
  '/开始    开一局',
  '/猜 42   猜一个数字',
  '/状态    看当前范围和剩余次数',
  '/放弃    放弃本局，不记战绩',
  '/战绩    看自己的累计战绩',
  '/帮助    查看这条说明',
].join('\n');

type GameStatus = 'playing' | 'won' | 'lost';

interface GameState {
  target: number;
  low: number;
  high: number;
  attempts: number;
  status: GameStatus;
  startedAt: number;
  lastGuessId?: string;
}

interface Stats {
  games: number;
  wins: number;
  best: number;
  total: number;
}

function gameKey(ctx: MessageCtx): string {
  return 'game:' + ctx.conversationId + ':' + ctx.senderId;
}

function statsKey(ctx: MessageCtx): string {
  return 'stats:' + ctx.conversationId + ':' + ctx.senderId;
}

async function loadGame(ctx: MessageCtx): Promise<GameState | null> {
  const value = await ctx.kv.get(gameKey(ctx));
  return value && typeof value === 'object' ? (value as GameState) : null;
}

async function loadStats(ctx: MessageCtx): Promise<Stats> {
  const value = (await ctx.kv.get(statsKey(ctx))) as Partial<Stats> | null;
  return {
    games: Number(value?.games ?? 0),
    wins: Number(value?.wins ?? 0),
    best: Number(value?.best ?? 0),
    total: Number(value?.total ?? 0),
  };
}

function scoreFor(attempts: number): number {
  if (attempts <= 1) return 100;
  if (attempts === 2) return 70;
  if (attempts === 3) return 50;
  if (attempts === 4) return 30;
  return 15;
}

function commandOf(text: string): string {
  return text.replace(/^@[^\s]+\s+/, '').trim();
}

function parseGuess(text: string): number | null {
  const match = text.match(/^\/猜\s*(\d{1,3})$/) ?? text.match(/^\/guess\s*(\d{1,3})$/);
  if (!match) return null;
  const value = Number(match[1]);
  return Number.isInteger(value) && value >= 1 && value <= 100 ? value : null;
}

function rangeText(game: GameState): string {
  return '当前范围 ' + game.low + '-' + game.high + '，还剩 ' + (MAX_ATTEMPTS - game.attempts) + ' 次。';
}

export default defineBot({
  async onMessage(ctx) {
    const raw = (ctx.text ?? '').trim();
    if (raw.length === 0) return;
    if (await handleBasic(ctx)) return;
    const text = commandOf(raw);

    if (text === '/帮助' || text === '/help') {
      reply(HELP);
      return;
    }

    if (text === '/开始' || text === '/start') {
      const current = await loadGame(ctx);
      if (current?.status === 'playing') {
        reply('已有进行中的对局。\n' + rangeText(current) + '\n直接发 /猜 数字，或 /放弃 重来。');
        return;
      }
      const target = 1 + Math.floor(Math.random() * 100);
      const next: GameState = {
        target,
        low: 1,
        high: 100,
        attempts: 0,
        status: 'playing',
        startedAt: Date.now(),
      };
      await ctx.kv.set(gameKey(ctx), next, { ttlMs: GAME_TTL_MS });
      reply('我想好了一个 1-100 的整数。\n发 /猜 数字，5 次机会。');
      return;
    }

    if (text === '/状态' || text === '/status') {
      const game = await loadGame(ctx);
      if (!game || game.status !== 'playing') {
        reply('当前没有进行中的对局。发 /开始 开一局。');
        return;
      }
      reply(rangeText(game) + '\n已猜 ' + game.attempts + ' 次。');
      return;
    }

    if (text === '/放弃' || text === '/quit') {
      const game = await loadGame(ctx);
      if (!game || game.status !== 'playing') {
        reply('当前没有进行中的对局。');
        return;
      }
      await ctx.kv.delete(gameKey(ctx));
      reply('已放弃本局，不记战绩。发 /开始 再来。');
      return;
    }

    if (text === '/战绩' || text === '/stats') {
      const stats = await loadStats(ctx);
      reply(
        '战绩：' +
          stats.games +
          ' 局，' +
          stats.wins +
          ' 胜；最高单局 ' +
          stats.best +
          ' 分，累计 ' +
          stats.total +
          ' 分。',
      );
      return;
    }

    const guess = parseGuess(text);
    if (guess === null) {
      if (/^\/猜\s*/.test(text) || /^\/guess\s*/.test(text)) {
        reply('请发 1-100 的整数，例如 /猜 42。');
        return;
      }
      if (text.startsWith('/')) {
        reply('不认识的命令。\n' + HELP);
        return;
      }
      if (ctx.kind !== 'private') return;
      reply('发 /开始 开一局，或 /帮助 查看命令。');
      return;
    }

    const game = await loadGame(ctx);
    if (!game || game.status !== 'playing') {
      reply('当前没有进行中的对局。发 /开始 开一局。');
      return;
    }
    if (game.lastGuessId === ctx.messageId) {
      reply('这次猜测已经处理过，不要重复发。');
      return;
    }

    game.attempts += 1;
    game.lastGuessId = ctx.messageId;
    const stats = await loadStats(ctx);

    if (guess === game.target) {
      const score = scoreFor(game.attempts);
      const nextStats = {
        games: stats.games + 1,
        wins: stats.wins + 1,
        best: Math.max(stats.best, score),
        total: stats.total + score,
      };
      const finished: GameState = { ...game, status: 'won' };
      // 对局状态和战绩一起写，避免“已赢但战绩没加”或重放时重复加分。
      await ctx.kv.setMany([
        { key: gameKey(ctx), value: finished },
        { key: statsKey(ctx), value: nextStats },
      ]);
      await ctx.kv.delete(gameKey(ctx));
      reply(
        '猜中了！用了 ' +
          game.attempts +
          ' 次，得 ' +
          score +
          ' 分。\n当前累计 ' +
          nextStats.total +
          ' 分，最高单局 ' +
          nextStats.best +
          ' 分。',
      );
      return;
    }

    if (guess < game.target) {
      game.low = Math.max(game.low, guess + 1);
    } else {
      game.high = Math.min(game.high, guess - 1);
    }

    if (game.attempts >= MAX_ATTEMPTS) {
      const nextStats = { ...stats, games: stats.games + 1 };
      const finished: GameState = { ...game, status: 'lost' };
      await ctx.kv.setMany([
        { key: gameKey(ctx), value: finished },
        { key: statsKey(ctx), value: nextStats },
      ]);
      await ctx.kv.delete(gameKey(ctx));
      reply('5 次机会用完了，答案是 ' + game.target + '。本局不记胜利；发 /开始 再来。');
      return;
    }

    await ctx.kv.set(gameKey(ctx), game, { ttlMs: GAME_TTL_MS });
    reply((guess < game.target ? '太小了。' : '太大了。') + '\n' + rangeText(game));
  },
});
