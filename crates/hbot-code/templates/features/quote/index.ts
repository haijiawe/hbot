// 语录：最小配置驱动的随机回复。
//
// 配置: { "quotes": ["第一句", "第二句"] }
// 空数组或非法配置时使用内置示例；最多取 200 条，避免一条消息输出过长。
import { reply, type FeatureModule } from 'hbot';

const DEFAULT_QUOTES = [
  '今天也要好好吃饭。',
  '慢一点，比较快。',
  '先把小事做完，再谈大事。',
];

function quotesOf(config: unknown): string[] {
  if (config === null || typeof config !== 'object') return DEFAULT_QUOTES;
  const raw = (config as { quotes?: unknown }).quotes;
  if (!Array.isArray(raw)) return DEFAULT_QUOTES;
  const quotes = raw
    .filter((item): item is string => typeof item === 'string' && item.trim() !== '')
    .slice(0, 200)
    .map((item) => item.trim());
  return quotes.length === 0 ? DEFAULT_QUOTES : quotes;
}

export const quoteFeature: FeatureModule = {
  id: 'quote',
  async onMessage(ctx) {
    const quotes = quotesOf(ctx.feature.config('quote'));
    const quote = quotes[Math.floor(Math.random() * quotes.length)] as string;
    reply(quote);
  },
};

export default quoteFeature;
