// 钓鱼模拟器：按“会话 + 发送者”存鱼篓，纯文本、不联网。
//
// `/钓鱼` 有 30 秒冷却；`/鱼篓` 看最近 10 条；`/卖鱼` 把鱼篓换成 `coins:`，
// 供 `wallet` 读取。鱼和重量都是本地随机，不是真实钓鱼数据。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 7 * 24 * 60 * 60 * 1000;
const COOLDOWN_MS = 30 * 1000;
const MAX_CATCHES = 20;

interface Fish {
  name: string;
  rarity: string;
  minKg: number;
  maxKg: number;
  price: number;
  chance: number;
}

interface Catch {
  name: string;
  rarity: string;
  kg: number;
  value: number;
}

interface Fishing {
  lastAt: number;
  catches: Catch[];
}

const FISH: Fish[] = [
  { name: '鲫鱼', rarity: '普通', minKg: 0.2, maxKg: 0.8, price: 12, chance: 30 },
  { name: '鲤鱼', rarity: '普通', minKg: 0.5, maxKg: 2.5, price: 10, chance: 30 },
  { name: '草鱼', rarity: '普通', minKg: 1, maxKg: 4, price: 14, chance: 20 },
  { name: '鲈鱼', rarity: '少见', minKg: 0.5, maxKg: 2, price: 25, chance: 10 },
  { name: '黄花鱼', rarity: '少见', minKg: 0.3, maxKg: 1.2, price: 30, chance: 6 },
  { name: '鲳鱼', rarity: '少见', minKg: 0.4, maxKg: 1.5, price: 28, chance: 5 },
  { name: '鳗鱼', rarity: '稀有', minKg: 0.8, maxKg: 3, price: 50, chance: 2 },
  { name: '石斑鱼', rarity: '稀有', minKg: 1, maxKg: 5, price: 60, chance: 1 },
  { name: '金枪鱼', rarity: '史诗', minKg: 3, maxKg: 12, price: 100, chance: 0.8 },
  { name: '锦鲤', rarity: '传说', minKg: 1, maxKg: 6, price: 200, chance: 0.2 },
  { name: '旧靴子', rarity: '垃圾', minKg: 0.5, maxKg: 1.5, price: 1, chance: 5 },
];

function keyOf(ctx: { conversationId: string; senderId: string }, prefix: string): string {
  return prefix + ctx.conversationId + ':' + ctx.senderId;
}

function isCatch(value: unknown): value is Catch {
  if (value === null || typeof value !== 'object') return false;
  const item = value as Partial<Catch>;
  return (
    typeof item.name === 'string' &&
    typeof item.rarity === 'string' &&
    typeof item.kg === 'number' &&
    Number.isFinite(item.kg) &&
    typeof item.value === 'number' &&
    Number.isFinite(item.value)
  );
}

function isFishing(value: unknown): value is Fishing {
  if (value === null || typeof value !== 'object') return false;
  const state = value as Partial<Fishing>;
  return (
    typeof state.lastAt === 'number' &&
    Number.isFinite(state.lastAt) &&
    Array.isArray(state.catches) &&
    state.catches.every(isCatch)
  );
}

function pickFish(): Fish {
  const total = FISH.reduce((sum, fish) => sum + fish.chance, 0);
  let roll = Math.random() * total;
  for (const fish of FISH) {
    roll -= fish.chance;
    if (roll <= 0) return fish;
  }
  return FISH[0] as Fish;
}

function totalValue(catches: Catch[]): number {
  return catches.reduce((sum, item) => sum + item.value, 0);
}

export const mcfishFeature: FeatureModule = {
  id: 'mcfish',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const fishKey = keyOf(ctx, 'fish:');
    const coinsKey = keyOf(ctx, 'coins:');
    const stored = await ctx.kv.get(fishKey);
    const state: Fishing = isFishing(stored) ? stored : { lastAt: 0, catches: [] };

    if (name === '鱼篓') {
      if (state.catches.length === 0) {
        reply('鱼篓是空的。发 /钓鱼 试试。');
        return;
      }
      const lines = state.catches.slice(-10).map(
        (item) => '  ' + item.name + '（' + item.rarity + '）' + item.kg.toFixed(1) + 'kg / ' + item.value + ' 鱼币',
      );
      reply('鱼篓（共 ' + state.catches.length + ' 条，估价 ' + totalValue(state.catches) + ' 鱼币）：\n' + lines.join('\n'));
      return;
    }

    if (name === '卖鱼') {
      if (state.catches.length === 0) {
        reply('鱼篓是空的，没有可卖的鱼。');
        return;
      }
      const value = totalValue(state.catches);
      const before = Number((await ctx.kv.get(coinsKey)) ?? 0);
      const after = (Number.isFinite(before) ? before : 0) + value;
      await ctx.kv.set(coinsKey, after);
      await ctx.kv.set(fishKey, { lastAt: state.lastAt, catches: [] }, { ttlMs: TTL_MS });
      reply('卖出 ' + state.catches.length + ' 条鱼，获得 ' + value + ' 鱼币。当前鱼币：' + after + '。');
      return;
    }

    const now = Date.now();
    const remain = COOLDOWN_MS - (now - state.lastAt);
    if (remain > 0) {
      reply('鱼竿还在冷却，约 ' + Math.ceil(remain / 1000) + ' 秒后再试。');
      return;
    }

    const fish = pickFish();
    const kg = Math.round((fish.minKg + Math.random() * (fish.maxKg - fish.minKg)) * 10) / 10;
    const value = Math.max(1, Math.round(kg * fish.price));
    const caught: Catch = { name: fish.name, rarity: fish.rarity, kg, value };
    const catches = [...state.catches, caught].slice(-MAX_CATCHES);
    await ctx.kv.set(fishKey, { lastAt: now, catches }, { ttlMs: TTL_MS });

    reply(
      '钓到 ' +
        fish.name +
        '（' +
        fish.rarity +
        '）！\n重量：' +
        kg.toFixed(1) +
        ' kg\n估价：' +
        value +
        ' 鱼币\n发 /鱼篓 查看，发 /卖鱼 出售。',
    );
  },
};

export default mcfishFeature;
