// 每日签到：演示「宿主路由 + 会话级配置 + KV 状态」。
//
// 配置来自 `ctx.feature.config('checkin')`（UI 里按会话覆盖），键是 JSON：
//   { "pointsPerDay": 3 }
// 未配置时用默认值；非法值夹到 0–100，不让一个手滑的配置把积分发成负数。
//
// 连续签到只记录最近一次，不保存完整签到历史；断签后从 1 重新计数。
// 每连续 7 天额外奖励 7 分，奖励是固定的，不跟 `pointsPerDay` 叠加计算。
import { reply, type FeatureModule } from 'hbot';

const DEFAULT_POINTS = 3;
const MAX_POINTS = 100;
const STREAK_BONUS = 7;
const STREAK_DAYS = 7;
const DAY_MS = 24 * 60 * 60 * 1000;
const STREAK_TTL_MS = 4 * DAY_MS;
// 模板面向中文社群，签到按 UTC+8 的自然日切；其他时区把偏移改成自己的。
const DAY_OFFSET_MS = 8 * 60 * 60 * 1000;

interface Streak {
  count: number;
  day: string;
  dayNumber: number;
}

function pointsOf(config: unknown): number {
  if (config === null || typeof config !== 'object') return DEFAULT_POINTS;
  const raw = (config as { pointsPerDay?: unknown }).pointsPerDay;
  if (typeof raw !== 'number' || !Number.isFinite(raw)) return DEFAULT_POINTS;
  return Math.max(0, Math.min(MAX_POINTS, Math.floor(raw)));
}

function dayKey(receivedAt: number): string {
  const shifted = new Date(receivedAt + DAY_OFFSET_MS);
  return (
    shifted.getUTCFullYear() + '-' + (shifted.getUTCMonth() + 1) + '-' + shifted.getUTCDate()
  );
}

function dayNumber(receivedAt: number): number {
  return Math.floor((receivedAt + DAY_OFFSET_MS) / DAY_MS);
}

function isStreak(value: unknown): value is Streak {
  if (value === null || typeof value !== 'object') return false;
  const streak = value as Partial<Streak>;
  return (
    typeof streak.count === 'number' &&
    Number.isInteger(streak.count) &&
    streak.count > 0 &&
    typeof streak.day === 'string' &&
    typeof streak.dayNumber === 'number' &&
    Number.isInteger(streak.dayNumber)
  );
}

function bonusFor(count: number): number {
  return count > 0 && count % STREAK_DAYS === 0 ? STREAK_BONUS : 0;
}

function numberOrZero(value: unknown): number {
  const number = Number(value ?? 0);
  return Number.isFinite(number) ? number : 0;
}

export const checkinFeature: FeatureModule = {
  id: 'checkin',
  async onMessage(ctx) {
    const pointsKey = 'points:' + ctx.conversationId + ':' + ctx.senderId;
    const streakKey = 'streak:' + ctx.conversationId + ':' + ctx.senderId;
    const savedStreak = await ctx.kv.get(streakKey);
    const streak = isStreak(savedStreak) ? savedStreak : null;

    if (ctx.command?.name === '我的' || ctx.command?.name === 'me') {
      const points = numberOrZero(await ctx.kv.get(pointsKey));
      const count = streak?.count ?? 0;
      reply(
        '你的积分：' +
          points +
          '。连续签到：' +
          count +
          ' 天。发 /签到 每天领 ' +
          pointsOf(ctx.feature.config('checkin')) +
          ' 分；每连续 ' +
          STREAK_DAYS +
          ' 天额外 +' +
          STREAK_BONUS +
          ' 分。',
      );
      return;
    }

    const today = dayKey(ctx.receivedAt);
    const todayNumber = dayNumber(ctx.receivedAt);
    const checkinKey = 'checkin:' + ctx.conversationId + ':' + ctx.senderId + ':' + today;
    if (await ctx.kv.get(checkinKey)) {
      reply(
        '今天已经签到过了。' +
          (streak === null ? '' : '连续签到 ' + streak.count + ' 天。'),
      );
      return;
    }

    const count =
      streak !== null && streak.dayNumber === todayNumber - 1 ? streak.count + 1 : 1;
    const base = pointsOf(ctx.feature.config('checkin'));
    const bonus = bonusFor(count);
    const gained = base + bonus;
    const total = numberOrZero(await ctx.kv.get(pointsKey)) + gained;
    await ctx.kv.set(pointsKey, total);
    await ctx.kv.set(
      streakKey,
      { count, day: today, dayNumber: todayNumber },
      { ttlMs: STREAK_TTL_MS },
    );
    await ctx.kv.set(checkinKey, { at: ctx.receivedAt }, { ttlMs: 2 * DAY_MS });
    reply(
      '签到成功，+' +
        gained +
        ' 积分' +
        (bonus > 0 ? '（连续 ' + count + ' 天奖励 +' + bonus + '）' : '') +
        '。连续签到 ' +
        count +
        ' 天。当前积分：' +
        total +
        '。',
    );
  },
};

export default checkinFeature;
