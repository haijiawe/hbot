// 风控提醒：没有命令、只在普通消息上生效的功能包。
//
// 它演示「默认沉默」：只有同一会话同一用户一分钟第 6 条、或命中风控词时才说话。
// 风控只做提醒 + KV 记录，不自动踢人/禁言；真要操作群成员时必须显式调用
// `ctx.group.perform`，并先确认机器人在该平台有管理员权限。
import { reply, type FeatureModule } from 'hbot';

const MINUTE_MS = 60 * 1000;
const DAY_MS = 24 * 60 * 60 * 1000;
const RISK_WARN_MS = 10 * MINUTE_MS;

export const RISK_WORDS = [
  '刷屏',
  '广告',
  '外挂',
  '代练',
  '博彩',
  '诈骗',
  '加微信',
  '私聊领取',
];

const MAX_CUSTOM_WORDS = 50;

function riskWordsOf(config: unknown): string[] {
  if (config === null || typeof config !== 'object') return RISK_WORDS;
  const raw = (config as { words?: unknown }).words;
  if (!Array.isArray(raw)) return RISK_WORDS;
  return raw
    .filter((word): word is string => typeof word === 'string')
    .map((word) => word.trim().toLowerCase())
    .filter((word) => word.length > 0)
    .slice(0, MAX_CUSTOM_WORDS);
}

export const guardFeature: FeatureModule = {
  id: 'guard',
  async onMessage(ctx) {
    const raw = (ctx.text ?? '').trim();
    if (raw.length === 0) return;

    const minute = Math.floor(ctx.receivedAt / MINUTE_MS);
    const rateKey = 'rate:' + ctx.conversationId + ':' + ctx.senderId + ':' + minute;
    const count = Number((await ctx.kv.get(rateKey)) ?? 0) + 1;
    await ctx.kv.set(rateKey, count, { ttlMs: 90_000 });
    if (count === 6) {
      reply('慢一点，同一分钟已经发了 6 条。');
      return;
    }

    const normalized = raw.toLowerCase();
    if (!riskWordsOf(ctx.feature.config('guard')).some((word) => normalized.includes(word))) {
      return;
    }

    const riskKey = 'risk:' + ctx.conversationId + ':' + ctx.senderId;
    const riskCount = Number((await ctx.kv.get(riskKey)) ?? 0) + 1;
    await ctx.kv.set(riskKey, riskCount, { ttlMs: DAY_MS });

    const warnKey = 'risk-warn:' + ctx.conversationId + ':' + ctx.senderId;
    const lastWarn = Number((await ctx.kv.get(warnKey)) ?? 0);
    if (Date.now() - lastWarn >= RISK_WARN_MS) {
      await ctx.kv.set(warnKey, Date.now(), { ttlMs: DAY_MS });
      reply('提醒：这条消息命中群规风控词，已记录。请发 /规则 查看群规。');
    }
  },
};

export default guardFeature;
