import { defineBot, reply } from 'hbot';
import { GROUP_RULES, HELP, RISK_WORDS } from './rules';

// 群聊默认沉默：只有命令、刷屏提醒和风控词才说话。
const MINUTE_MS = 60 * 1000;
const DAY_MS = 24 * 60 * 60 * 1000;
const RISK_WARN_MS = 10 * MINUTE_MS;
const CHECKIN_POINTS = 3;

function dayKey(): string {
  const now = new Date();
  return now.getFullYear() + '-' + (now.getMonth() + 1) + '-' + now.getDate();
}

function containsRisk(text: string): boolean {
  const normalized = text.toLowerCase();
  return RISK_WORDS.some((word) => normalized.includes(word));
}

// 允许 `@机器人 /规则` 这种写法；真正属于谁的 @ 由平台适配器决定。
function commandOf(text: string): string {
  return text.replace(/^@[^\s]+\s+/, '').trim();
}

export default defineBot({
  async onMessage(ctx) {
    const raw = (ctx.text ?? '').trim();
    if (raw.length === 0) return;

    const conversation = ctx.conversationId;
    const sender = ctx.senderId;
    const minute = Math.floor(Date.now() / MINUTE_MS);
    const rateKey = 'rate:' + conversation + ':' + sender + ':' + minute;
    const count = Number((await ctx.kv.get(rateKey)) ?? 0) + 1;
    await ctx.kv.set(rateKey, count, { ttlMs: 90_000 });
    if (count === 6) {
      reply('慢一点，同一分钟已经发了 6 条。');
      return;
    }

    const text = commandOf(raw);
    if (text === '/帮助' || text === '/help') {
      reply(HELP);
      return;
    }
    if (text === '/规则' || text === '/rules') {
      reply(GROUP_RULES);
      return;
    }

    const pointsKey = 'points:' + conversation + ':' + sender;
    if (text === '/签到' || text === '/checkin') {
      const checkinKey = 'checkin:' + conversation + ':' + sender + ':' + dayKey();
      if (await ctx.kv.get(checkinKey)) {
        reply('今天已经签到过了。');
        return;
      }
      const points = Number((await ctx.kv.get(pointsKey)) ?? 0) + CHECKIN_POINTS;
      await ctx.kv.set(pointsKey, points);
      await ctx.kv.set(checkinKey, { at: Date.now() }, { ttlMs: 2 * DAY_MS });
      reply('签到成功，+' + CHECKIN_POINTS + ' 积分。当前积分：' + points + '。');
      return;
    }
    if (text === '/我的' || text === '/me') {
      const points = Number((await ctx.kv.get(pointsKey)) ?? 0);
      reply('你的积分：' + points + '。发 /签到 每天领 ' + CHECKIN_POINTS + ' 分。');
      return;
    }
    if (text.startsWith('/')) {
      reply('不认识的命令。\n' + HELP);
      return;
    }

    if (containsRisk(raw)) {
      const riskKey = 'risk:' + conversation + ':' + sender;
      const riskCount = Number((await ctx.kv.get(riskKey)) ?? 0) + 1;
      await ctx.kv.set(riskKey, riskCount, { ttlMs: DAY_MS });

      const warnKey = 'risk-warn:' + conversation + ':' + sender;
      const lastWarn = Number((await ctx.kv.get(warnKey)) ?? 0);
      if (Date.now() - lastWarn >= RISK_WARN_MS) {
        await ctx.kv.set(warnKey, Date.now(), { ttlMs: DAY_MS });
        reply('提醒：这条消息命中群规风控词，已记录。请发 /规则 查看群规。');
      }
      return;
    }

    // 普通闲聊不回复：群管 bot 的价值有一半在“知道什么时候不说话”。
  },
});
