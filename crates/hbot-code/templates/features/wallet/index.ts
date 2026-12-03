// 钱包：只读汇总，不提供转账。
//
// 签到积分沿用 checkin 的 `points:` 键；钓鱼鱼币沿用 mcfish 的 `coins:` 键。
// 两个来源都是本会话 + 发送者隔离；没有跨会话余额，也没有独立账本。
import { reply, type FeatureModule } from 'hbot';

function numberOrZero(value: unknown): number {
  const number = Number(value ?? 0);
  return Number.isFinite(number) ? number : 0;
}

export const walletFeature: FeatureModule = {
  id: 'wallet',
  async onMessage(ctx) {
    const pointsKey = 'points:' + ctx.conversationId + ':' + ctx.senderId;
    const coinsKey = 'coins:' + ctx.conversationId + ':' + ctx.senderId;
    const points = numberOrZero(await ctx.kv.get(pointsKey));
    const coins = numberOrZero(await ctx.kv.get(coinsKey));

    reply(
      '你的钱包：\n  签到积分：' +
        points +
        '\n  钓鱼鱼币：' +
        coins +
        '\n  合计：' +
        (points + coins) +
        '\n（只读汇总，不支持转账。）',
    );
  },
};

export default walletFeature;
