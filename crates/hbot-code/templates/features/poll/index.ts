// 投票：演示「会话级状态 + 命令参数 + 创建者校验」。
//
// 用法：
//   /投票 周末聚餐 | 火锅 | 烧烤 | 面
//   /投票 周末聚餐            ← 没有竖线时默认「赞成 / 反对」
//   /投 2                     ← 投第 2 个选项；同一人再投会改票
//   /结束投票                 ← 只有发起人能结束
// 结果存在 KV `poll:<conversationId>:current`，7 天后过期。
import { reply, type FeatureModule } from 'hbot';

const DAY_MS = 24 * 60 * 60 * 1000;
const MAX_QUESTION = 200;
const MAX_OPTIONS = 10;
const MAX_OPTION_CHARS = 30;

interface Poll {
  question: string;
  options: string[];
  votes: Record<string, number>;
  creator: string;
  closed: boolean;
  createdAt: number;
}

function keyOf(ctx: { conversationId: string }): string {
  return 'poll:' + ctx.conversationId + ':current';
}

function parsePoll(text: string): Poll | null {
  const args = text.trim();
  if (args.length > MAX_QUESTION + MAX_OPTIONS * (MAX_OPTION_CHARS + 3)) return null;
  let question: string;
  let options: string[];
  if (args.includes('|')) {
    const parts = args.split('|').map((part) => part.trim());
    question = parts[0] ?? '';
    options = parts.slice(1);
  } else {
    question = args;
    options = ['赞成', '反对'];
  }
  options = options.filter((option) => option !== '');
  if (question === '' || question.length > MAX_QUESTION) return null;
  if (options.length < 2 || options.length > MAX_OPTIONS) return null;
  if (options.some((option) => option.length > MAX_OPTION_CHARS)) return null;
  return {
    question,
    options,
    votes: {},
    creator: '',
    closed: false,
    createdAt: 0,
  };
}

function countsOf(poll: Poll): number[] {
  const counts = poll.options.map(() => 0);
  for (const index of Object.values(poll.votes)) {
    if (Number.isInteger(index) && index >= 0 && index < counts.length) counts[index] += 1;
  }
  return counts;
}

function render(poll: Poll): string {
  const counts = countsOf(poll);
  const lines = poll.options.map((option, index) => {
    return '  ' + (index + 1) + '. ' + option + '：' + counts[index] + ' 票';
  });
  const total = Object.keys(poll.votes).length;
  return (
    '投票：' +
    poll.question +
    (poll.closed ? '（已结束）' : '') +
    '\n' +
    lines.join('\n') +
    '\n共 ' +
    total +
    ' 人参与。' +
    (poll.closed ? '' : '发 /投 <序号> 参与。')
  );
}

async function load(ctx: { conversationId: string; kv: { get(key: string): Promise<unknown> } }) {
  const value = await ctx.kv.get(keyOf(ctx));
  if (value === null || typeof value !== 'object') return null;
  const poll = value as Poll;
  if (typeof poll.question !== 'string' || !Array.isArray(poll.options)) return null;
  if (poll.votes === null || typeof poll.votes !== 'object') poll.votes = {};
  return poll;
}

export const pollFeature: FeatureModule = {
  id: 'poll',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = keyOf(ctx);

    if (name === '投') {
      const poll = await load(ctx);
      if (poll === null) {
        reply('本会话还没有投票。先发 /投票 问题 | 选项1 | 选项2。');
        return;
      }
      if (poll.closed) {
        reply('这个投票已经结束了。');
        return;
      }
      const index = Number(args) - 1;
      if (!Number.isInteger(index) || index < 0 || index >= poll.options.length) {
        reply('用法：/投 1，序号从 1 到 ' + poll.options.length + '。');
        return;
      }
      poll.votes[ctx.senderId] = index;
      await ctx.kv.set(key, poll, { ttlMs: 7 * DAY_MS });
      reply('已投给「' + poll.options[index] + '」。');
      return;
    }

    if (name === '结束投票') {
      const poll = await load(ctx);
      if (poll === null) {
        reply('本会话还没有投票。');
        return;
      }
      if (poll.closed) {
        reply('这个投票已经结束了。');
        return;
      }
      if (poll.creator !== '' && poll.creator !== ctx.senderId) {
        reply('只有发起人可以结束这个投票。');
        return;
      }
      poll.closed = true;
      await ctx.kv.set(key, poll, { ttlMs: 7 * DAY_MS });
      reply(render(poll));
      return;
    }

    // `/投票` 无参数 = 查看当前投票；有参数 = 发起新投票。
    const existing = await load(ctx);
    if (args === '') {
      reply(existing === null ? '本会话还没有投票。发 /投票 问题 | 选项1 | 选项2。' : render(existing));
      return;
    }
    if (existing !== null && !existing.closed) {
      reply('已有进行中的投票：' + existing.question + '\n先发 /结束投票 再发起新的。');
      return;
    }
    const poll = parsePoll(args);
    if (poll === null) {
      reply(
        '用法：/投票 问题 | 选项1 | 选项2\n问题 1–200 字，选项 2–' +
          MAX_OPTIONS +
          ' 个、每个不超过 ' +
          MAX_OPTION_CHARS +
          ' 字。',
      );
      return;
    }
    poll.creator = ctx.senderId;
    poll.createdAt = ctx.receivedAt;
    await ctx.kv.set(key, poll, { ttlMs: 7 * DAY_MS });
    reply(render(poll));
  },
};

export default pollFeature;
