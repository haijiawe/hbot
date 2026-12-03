// 每日任务：把签到、发言、钓鱼三个已有状态汇总成一个可领取的任务面板。
//
// 不新开账本：签到读 `checkin:`，发言读 `ctx.history(50)`，钓鱼读 `fish:`；
// 奖励写回签到积分 `points:`。领奖键按 UTC+8 自然日，最多领一次。
import { reply, type FeatureModule } from 'hbot';

const DAY_MS = 24 * 60 * 60 * 1000;
const DAY_OFFSET_MS = 8 * 60 * 60 * 1000;
const HISTORY_LIMIT = 50;
const DEFAULT_REWARD = 5;

interface FishState {
  lastAt?: number;
}

function dayKey(receivedAt: number): string {
  const shifted = new Date(receivedAt + DAY_OFFSET_MS);
  return (
    shifted.getUTCFullYear() + '-' + (shifted.getUTCMonth() + 1) + '-' + shifted.getUTCDate()
  );
}

function numberOrZero(value: unknown): number {
  const number = Number(value ?? 0);
  return Number.isFinite(number) ? number : 0;
}

function rewardOf(value: unknown): number {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return DEFAULT_REWARD;
  const raw = (value as Record<string, unknown>).rewardPoints;
  if (typeof raw !== 'number' || !Number.isFinite(raw)) return DEFAULT_REWARD;
  return Math.max(0, Math.min(100, Math.floor(raw)));
}

function fishAt(value: unknown): number {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return 0;
  const raw = (value as FishState).lastAt;
  return typeof raw === 'number' && Number.isFinite(raw) ? raw : 0;
}

export const questFeature: FeatureModule = {
  id: 'quest',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const today = dayKey(ctx.receivedAt);
    const checkinKey = 'checkin:' + ctx.conversationId + ':' + ctx.senderId + ':' + today;
    const fishKey = 'fish:' + ctx.conversationId + ':' + ctx.senderId;
    const questKey = 'quest:' + ctx.conversationId + ':' + ctx.senderId + ':' + today;
    const pointsKey = 'points:' + ctx.conversationId + ':' + ctx.senderId;

    const history = await ctx.history(HISTORY_LIMIT);
    const todayMessages = history.filter(
      (row) =>
        row.direction === 'inbound' &&
        row.senderId === ctx.senderId &&
        Number.isFinite(row.at) &&
        dayKey(row.at) === today,
    ).length;

    const fishAtValue = fishAt(await ctx.kv.get(fishKey));
    const done = {
      checkin: Boolean(await ctx.kv.get(checkinKey)),
      messages: todayMessages >= 3,
      fishing: fishAtValue > 0 && dayKey(fishAtValue) === today,
    };
    const claimed = Boolean(await ctx.kv.get(questKey));
    const reward = rewardOf(ctx.feature.config('quest'));

    if (name === '领取任务') {
      if (claimed) {
        reply('今天的任务奖励已经领过了。明天再来。');
        return;
      }
      if (!done.checkin || !done.messages || !done.fishing) {
        reply(
          '还有任务没完成：' +
            [done.checkin ? '' : '签到', done.messages ? '' : '发言 3 条', done.fishing ? '' : '钓鱼 1 次']
              .filter((item) => item.length > 0)
              .join('、') +
            '。发 /每日任务 看进度。',
        );
        return;
      }
      const points = numberOrZero(await ctx.kv.get(pointsKey)) + reward;
      await ctx.kv.set(pointsKey, points);
      await ctx.kv.set(questKey, { at: ctx.receivedAt, reward }, { ttlMs: 2 * DAY_MS });
      reply('任务完成，+' + reward + ' 积分。当前积分：' + points + '。');
      return;
    }

    if (name === '每日任务') {
      const mark = (value: boolean): string => (value ? '✅' : '⬜');
      reply(
        '今日任务（' +
          today +
          '）：\n' +
          mark(done.checkin) +
          ' 签到\n' +
          mark(done.messages) +
          ' 发言 3 条（' +
          todayMessages +
          '/3）\n' +
          mark(done.fishing) +
          ' 钓鱼 1 次\n' +
          (claimed
            ? '奖励已领取。'
            : '全部完成后发 /领取任务，领 ' + reward + ' 积分。'),
      );
    }
  },
};

export default questFeature;
