// 游戏王卡价：读取 YGOPRODeck 公开卡价字段，只做参考展示，不提供交易。
//
// 默认关闭。打开前把 `db.ygoprodeck.com` 加进 `permissions.http`。
import { reply, type FeatureModule } from 'hbot';

const MAX_QUERY_CHARS = 80;

interface CardPrices {
  tcgplayer_price?: unknown;
  cardmarket_price?: unknown;
  ebay_price?: unknown;
  amazon_price?: unknown;
  coolstuffinc_price?: unknown;
}

interface YugiohCard {
  name?: unknown;
  card_prices?: CardPrices[];
}

interface YugiohResponse {
  data?: YugiohCard[];
  error?: unknown;
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function priceLine(label: string, value: unknown, symbol: string): string | null {
  const text = textOf(value, 20);
  if (text === '' || text === '0' || text === '0.00') return null;
  return label + '：' + symbol + text;
}

export const ygotradeFeature: FeatureModule = {
  id: 'ygotrade',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      reply('用法：/查价 青眼白龙；价格来自公开卡库，仅作参考。');
      return;
    }
    if (query.length > MAX_QUERY_CHARS) {
      reply('卡名太长，最多 ' + String(MAX_QUERY_CHARS) + ' 个字符。');
      return;
    }

    try {
      const response = await ctx.http.get(
        'https://db.ygoprodeck.com/api/v7/cardinfo.php?name=' + encodeURIComponent(query),
        {
          timeoutMs: 8000,
          headers: { Accept: 'application/json', 'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)' },
        },
      );
      if (response.status !== 200) {
        reply('游戏王卡库返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as YugiohResponse;
      const cards = Array.isArray(data.data) ? data.data : [];
      if (cards.length === 0) {
        const error = textOf(data.error, 80);
        reply(error === '' ? '没有找到这张卡。' : '游戏王卡库：' + error);
        return;
      }
      const card = cards[0];
      const prices = card.card_prices?.[0];
      const lines = ['游戏王卡价：' + (textOf(card.name, 80) || '(未命名卡)')];
      if (prices !== undefined) {
        const rows = [
          priceLine('TCGplayer', prices.tcgplayer_price, '$'),
          priceLine('Cardmarket', prices.cardmarket_price, '€'),
          priceLine('eBay', prices.ebay_price, '$'),
          priceLine('Amazon', prices.amazon_price, '$'),
          priceLine('CoolStuffInc', prices.coolstuffinc_price, '$'),
        ].filter((line): line is string => line !== null);
        lines.push(...rows);
      }
      if (lines.length === 1) lines.push('暂无公开卡价。');
      lines.push('价格来自公开卡库，仅作参考，不是交易报价。');
      reply(lines.join('\n'));
    } catch (error) {
      ctx.log('游戏王卡价查询失败：' + String(error));
      reply(
        '游戏王卡价查询失败：检查 hbot.json 的 permissions.http 是否允许 db.ygoprodeck.com，' +
          '以及本会话是否已打开游戏王卡价。',
      );
    }
  },
};

export default ygotradeFeature;
