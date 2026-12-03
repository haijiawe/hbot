// 积分商店：用签到积分买东西，背包按「会话 + 发送者」隔离。
//
// 只做虚拟物品，不接支付、不承诺现实权益；积分键沿用 checkin 的 `points:`。
import { reply, type FeatureModule } from 'hbot';

interface Item {
  name: string;
  price: number;
  desc: string;
}

const ITEMS: Item[] = [
  { name: '咖啡', price: 5, desc: '提神一小时' },
  { name: '鲜花', price: 10, desc: '送给自己或群友' },
  { name: '护身符', price: 20, desc: '今天运气 +1' },
];

function numberOrZero(value: unknown): number {
  const number = Number(value ?? 0);
  return Number.isFinite(number) ? number : 0;
}

function inventoryOf(value: unknown): Record<string, number> {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return {};
  const result: Record<string, number> = {};
  for (const [key, raw] of Object.entries(value as Record<string, unknown>)) {
    const count = Number(raw);
    if (Number.isInteger(count) && count > 0) result[key] = count;
  }
  return result;
}

export const shopFeature: FeatureModule = {
  id: 'shop',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const pointsKey = 'points:' + ctx.conversationId + ':' + ctx.senderId;
    const bagKey = 'bag:' + ctx.conversationId + ':' + ctx.senderId;

    if (name === '商店') {
      const lines = ITEMS.map((item) => '  ' + item.name + '：' + item.price + ' 积分（' + item.desc + '）');
      reply('商店：\n' + lines.join('\n') + '\n发 /购买 <商品名>。积分来自 /签到。');
      return;
    }

    if (name === '背包') {
      const bag = inventoryOf(await ctx.kv.get(bagKey));
      const entries = Object.entries(bag);
      if (entries.length === 0) {
        reply('背包是空的。发 /商店 看看能买什么。');
        return;
      }
      reply('你的背包：\n' + entries.map(([item, count]) => '  ' + item + ' ×' + count).join('\n'));
      return;
    }

    if (name === '购买') {
      const wanted = (ctx.command?.args ?? '').trim();
      const item = ITEMS.find((candidate) => candidate.name === wanted);
      if (item === undefined) {
        reply('没有这个商品。发 /商店 看列表，用法：/购买 <商品名>。');
        return;
      }
      const points = numberOrZero(await ctx.kv.get(pointsKey));
      if (points < item.price) {
        reply('积分不够：' + item.name + ' 需要 ' + item.price + '，你有 ' + points + '。发 /签到 领积分。');
        return;
      }
      const bag = inventoryOf(await ctx.kv.get(bagKey));
      bag[item.name] = (bag[item.name] ?? 0) + 1;
      await ctx.kv.set(pointsKey, points - item.price);
      await ctx.kv.set(bagKey, bag);
      reply('购买成功：' + item.name + '。剩余积分：' + (points - item.price) + '。发 /背包 查看。');
    }
  },
};

export default shopFeature;
