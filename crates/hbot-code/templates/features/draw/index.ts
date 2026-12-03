// 抽卡：演示「本会话配置驱动玩法」。
//
// 配置:
//   { "pool": [{ "name": "星辰", "rarity": "SSR", "weight": 1 }] }
// 没配置或配置非法时使用默认示例池；权重缺省 1，0 或负数会被忽略。
import { reply, type FeatureModule } from 'hbot';

interface Card {
  name: string;
  rarity: string;
  weight: number;
}

const DEFAULT_POOL: Card[] = [
  { name: '普通碎片', rarity: 'N', weight: 60 },
  { name: '精良装备', rarity: 'R', weight: 30 },
  { name: '稀有宝石', rarity: 'SR', weight: 9 },
  { name: '传说之星', rarity: 'SSR', weight: 1 },
];

function poolOf(config: unknown): Card[] {
  if (config === null || typeof config !== 'object') return DEFAULT_POOL;
  const raw = (config as { pool?: unknown }).pool;
  if (!Array.isArray(raw)) return DEFAULT_POOL;
  const pool: Card[] = [];
  for (const item of raw.slice(0, 100)) {
    if (item === null || typeof item !== 'object') continue;
    const value = item as { name?: unknown; rarity?: unknown; weight?: unknown };
    if (typeof value.name !== 'string' || value.name.trim() === '') continue;
    const weight =
      typeof value.weight === 'number' && Number.isFinite(value.weight)
        ? Math.max(0, Math.floor(value.weight))
        : 1;
    if (weight === 0) continue;
    pool.push({
      name: value.name.trim(),
      rarity:
        typeof value.rarity === 'string' && value.rarity.trim() !== ''
          ? value.rarity.trim()
          : 'N',
      weight,
    });
  }
  return pool.length === 0 ? DEFAULT_POOL : pool;
}

function pick(pool: Card[]): Card {
  const total = pool.reduce((sum, card) => sum + card.weight, 0);
  let roll = Math.random() * total;
  for (const card of pool) {
    roll -= card.weight;
    if (roll < 0) return card;
  }
  return pool[pool.length - 1] as Card;
}

// 稀有度是展示语义，不等于权重：SSR 权重通常最低，不能被当成“最高”。
const RARITY_RANK: Record<string, number> = { N: 1, R: 2, SR: 3, SSR: 4, UR: 5 };

function rarityRank(rarity: string): number {
  return RARITY_RANK[rarity.trim().toUpperCase()] ?? 0;
}

export const drawFeature: FeatureModule = {
  id: 'draw',
  async onMessage(ctx) {
    const pool = poolOf(ctx.feature.config('draw'));
    const ten = ctx.command?.name === '十连';
    if (!ten) {
      const card = pick(pool);
      reply('抽到：' + card.rarity + ' ' + card.name + '。');
      return;
    }
    const cards = Array.from({ length: 10 }, () => pick(pool));
    const best = cards.reduce((left, right) =>
      rarityRank(right.rarity) > rarityRank(left.rarity) ? right : left,
    );
    const lines = cards.map(
      (card, index) => '  ' + (index + 1) + '. ' + card.rarity + ' ' + card.name,
    );
    reply(
      '十连结果：\n' +
        lines.join('\n') +
        '\n最高稀有度：' +
        best.rarity +
        ' ' +
        best.name +
        '。',
    );
  },
};

export default drawFeature;
