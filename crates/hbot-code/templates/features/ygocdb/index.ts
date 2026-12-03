// 游戏王卡查：读取 YGOPRODeck 公开卡库，只返回文本卡面信息。
//
// 默认关闭。打开前把 `db.ygoprodeck.com` 加进 `permissions.http`。
import { reply, type FeatureModule } from 'hbot';

const MAX_QUERY_CHARS = 80;

interface YugiohCard {
  name?: unknown;
  type?: unknown;
  attribute?: unknown;
  race?: unknown;
  level?: unknown;
  atk?: unknown;
  def?: unknown;
  desc?: unknown;
  archetype?: unknown;
}

interface YugiohResponse {
  data?: YugiohCard[];
  error?: unknown;
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function valueOf(value: unknown, max = 40): string {
  if (typeof value === 'string') return value.trim().slice(0, max) || '未知';
  if (typeof value === 'number') return String(value);
  return '未知';
}

export const ygocdbFeature: FeatureModule = {
  id: 'ygocdb',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      reply('用法：/查卡 青眼白龙；只查公开卡库，返回第一条匹配。');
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
      const lines = [
        '游戏王卡：' + (textOf(card.name, 80) || '(未命名卡)'),
        '类型：' + valueOf(card.type, 60),
      ];
      const attribute = textOf(card.attribute, 20);
      const race = textOf(card.race, 30);
      if (attribute !== '' || race !== '') {
        lines.push('属性：' + (attribute || '未知') + ' / 种族：' + (race || '未知'));
      }
      const level = valueOf(card.level, 10);
      const atk = valueOf(card.atk, 10);
      const def = valueOf(card.def, 10);
      lines.push('等级：' + level + ' / ATK ' + atk + ' / DEF ' + def);
      const archetype = textOf(card.archetype, 50);
      if (archetype !== '') lines.push('系列：' + archetype);
      const desc = textOf(card.desc, 300);
      if (desc !== '') lines.push('描述：' + desc);
      reply(lines.join('\n'));
    } catch (error) {
      ctx.log('游戏王卡查失败：' + String(error));
      reply(
        '游戏王卡查失败：检查 hbot.json 的 permissions.http 是否允许 db.ygoprodeck.com，' +
          '以及本会话是否已打开游戏王卡查。',
      );
    }
  },
};

export default ygocdbFeature;
