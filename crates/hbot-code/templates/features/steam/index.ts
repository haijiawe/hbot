// Steam 商店搜索：只查公开商店条目，不接 Steam Web API key、不读账号数据。
//
// 默认关闭。打开前把 `store.steampowered.com` 加进 `permissions.http`。
import { reply, type FeatureModule } from 'hbot';

const MAX_QUERY_CHARS = 80;
const MAX_RESULTS = 3;

interface SteamPrice {
  currency?: unknown;
  final?: unknown;
  discount_percent?: unknown;
}

interface SteamPlatforms {
  windows?: unknown;
  mac?: unknown;
  linux?: unknown;
}

interface SteamItem {
  id?: unknown;
  name?: unknown;
  price?: SteamPrice;
  platforms?: SteamPlatforms;
}

interface SteamSearchResponse {
  total?: unknown;
  items?: SteamItem[];
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function idOf(value: unknown): string {
  return typeof value === 'string' || typeof value === 'number' ? String(value) : '';
}

function priceOf(price: SteamPrice | undefined): string {
  if (price === undefined) return '免费或未标价';
  const final = Number(price.final);
  if (!Number.isFinite(final)) return '免费或未标价';
  const currency = textOf(price.currency, 8);
  const amount = (final / 100).toFixed(2);
  const base = currency === 'CNY' ? '¥' + amount : currency === '' ? amount : currency + ' ' + amount;
  const discount = Number(price.discount_percent);
  return Number.isFinite(discount) && discount > 0 ? base + '（-' + discount + '%）' : base;
}

function platformsOf(platforms: SteamPlatforms | undefined): string {
  if (platforms === undefined) return '平台未知';
  const names: string[] = [];
  if (platforms.windows === true) names.push('Win');
  if (platforms.mac === true) names.push('Mac');
  if (platforms.linux === true) names.push('Linux');
  return names.length === 0 ? '平台未知' : names.join('/');
}

export const steamFeature: FeatureModule = {
  id: 'steam',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      reply('用法：/steam portal；只搜索公开商店条目，返回前 3 个结果。');
      return;
    }
    if (query.length > MAX_QUERY_CHARS) {
      reply('关键词太长，最多 ' + String(MAX_QUERY_CHARS) + ' 个字符。');
      return;
    }

    const url =
      'https://store.steampowered.com/api/storesearch/?term=' +
      encodeURIComponent(query) +
      '&l=schinese&cc=CN';
    try {
      const response = await ctx.http.get(url, {
        timeoutMs: 8000,
        headers: { Accept: 'application/json', 'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)' },
      });
      if (response.status !== 200) {
        reply('Steam 商店返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as SteamSearchResponse;
      const items = Array.isArray(data.items) ? data.items : [];
      if (items.length === 0) {
        reply('没有找到与「' + query + '」匹配的 Steam 商店条目。');
        return;
      }
      const lines = items.slice(0, MAX_RESULTS).map((item, index) => {
        const name = textOf(item.name, 120) || '(未命名条目)';
        const id = idOf(item.id);
        const link = id === '' ? '' : '\n   https://store.steampowered.com/app/' + id;
        return (
          String(index + 1) +
          '. ' +
          name +
          '（' +
          priceOf(item.price) +
          '）\n   ' +
          platformsOf(item.platforms) +
          link
        );
      });
      reply('Steam 商店搜索「' + query + '」：\n' + lines.join('\n'));
    } catch (error) {
      ctx.log('Steam 商店搜索失败：' + String(error));
      reply(
        'Steam 商店搜索失败：检查 hbot.json 的 permissions.http 是否允许 store.steampowered.com，' +
          '以及本会话是否已打开 Steam 搜索。',
      );
    }
  },
};

export default steamFeature;
