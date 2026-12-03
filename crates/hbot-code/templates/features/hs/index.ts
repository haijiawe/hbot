// 炉石卡牌查询：用暴雪官网卡牌库的公开 JSON 搜索。
//
// 原实现直接拉 HearthstoneJSON 的 `cards.collectible.json`，约 2.6 MB，首包
// 就可能吃掉 2 秒 handler 预算。这里改用 `hearthstone.blizzard.com/en-us/api/cards`
// 的 `name` 过滤：一次只回匹配的少量卡牌，通常 1–2 KB，能在一次消息里答完。
// 注意必须直接走 `/en-us`：无 UA 的 `/api/cards` 会 307 跳到这里，而宿主不跟随重定向。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://hearthstone.blizzard.com/en-us/api/cards';
const MAX_BYTES = 512 * 1024;

type Card = {
  name?: string;
  text?: string;
  flavorText?: string;
  manaCost?: number;
  classId?: number;
  cardTypeId?: number;
  rarityId?: number;
};

type Response = { cards?: Card[] };

const CLASSES: Record<number, string> = {
  2: '德鲁伊',
  3: '猎人',
  4: '法师',
  5: '圣骑士',
  6: '牧师',
  7: '潜行者',
  8: '萨满',
  9: '术士',
  10: '战士',
  12: '中立',
  14: '恶魔猎手',
  17: '死亡骑士',
};

const TYPES: Record<number, string> = {
  3: '英雄',
  4: '随从',
  5: '法术',
  7: '武器',
  10: '英雄技能',
};

const RARITIES: Record<number, string> = {
  1: '普通',
  2: '免费',
  3: '稀有',
  4: '史诗',
  5: '传说',
};

function plain(value: unknown): string {
  return typeof value === 'string'
    ? value.replace(/<[^>]*>/g, '').replace(/\s+/g, ' ').trim()
    : '';
}

function describe(card: Card): string {
  const meta = [
    card.manaCost === undefined ? '' : card.manaCost + ' 费',
    card.classId === undefined ? '' : (CLASSES[card.classId] ?? ''),
    card.cardTypeId === undefined ? '' : (TYPES[card.cardTypeId] ?? ''),
    card.rarityId === undefined ? '' : (RARITIES[card.rarityId] ?? ''),
  ].filter((item) => item !== '');
  const text = plain(card.text);
  return (
    '《' + (card.name ?? '未知卡牌') + '》' +
    (meta.length > 0 ? '（' + meta.join(' / ') + '）' : '') +
    (text !== '' ? '\n' + text : '')
  );
}

export const hsFeature: FeatureModule = {
  id: 'hs',
  async onMessage(ctx: MessageCtx) {
    const keyword = (ctx.command?.args ?? '').trim();
    if (keyword === '') {
      reply('用法：/炉石 火球术；按卡牌名称搜索，最多回 3 条。');
      return;
    }

    let cards: Card[];
    try {
      const url =
        ENDPOINT +
        '?locale=zh_CN&name=' +
        encodeURIComponent(keyword.slice(0, 40));
      const response = await ctx.http.get(url, {
        timeoutMs: 10000,
        maxBytes: MAX_BYTES,
        headers: { Accept: 'application/json' },
      });
      if (response.status !== 200) {
        reply('炉石卡牌库返回 HTTP ' + response.status + '，请稍后再试。');
        return;
      }
      const parsed = JSON.parse(response.body) as Response;
      cards = Array.isArray(parsed.cards) ? parsed.cards : [];
    } catch (error) {
      ctx.log('hs 搜索失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('炉石查询需要 permissions.http 允许 hearthstone.blizzard.com。');
      } else {
        reply('炉石卡牌搜索暂时不可用，请稍后再试。');
      }
      return;
    }

    if (cards.length === 0) {
      reply('没有找到与「' + keyword + '」匹配的炉石卡牌。');
      return;
    }
    reply(cards.slice(0, 3).map(describe).join('\n\n'));
  },
};

export default hsFeature;
