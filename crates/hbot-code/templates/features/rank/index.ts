// 积分/财富排行：读签到功能包写的 `points:` 与钓鱼功能包写的 `coins:`。
//
// KV 没有范围查询，只有前缀列举；所以这里最多各扫 200 个键、取前 10 名。
// 这是示例级排行榜，不是高并发计分系统；真实项目应把积分放进 ctx.sql。
import { reply, type FeatureModule } from 'hbot';

const PREFIX_LIMIT = 200;
const TOP = 10;

interface RankContext {
  conversationId: string;
  kv: {
    list(prefix?: string): Promise<string[]>;
    get(key: string): Promise<unknown>;
  };
}

interface WealthRow {
  sender: string;
  points: number;
  coins: number;
  total: number;
}

async function readValues(
  ctx: RankContext,
  prefix: string,
): Promise<Map<string, number>> {
  const keys = await ctx.kv.list(prefix);
  const values = new Map<string, number>();
  for (const key of keys.slice(0, PREFIX_LIMIT)) {
    const value = Number(await ctx.kv.get(key));
    if (!Number.isFinite(value) || value <= 0) continue;
    values.set(key.slice(prefix.length), value);
  }
  return values;
}

export const rankFeature: FeatureModule = {
  id: 'rank',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const pointsPrefix = 'points:' + ctx.conversationId + ':';
    const points = await readValues(ctx, pointsPrefix);

    if (name === '财富榜' || name === 'wealth') {
      const coins = await readValues(ctx, 'coins:' + ctx.conversationId + ':');
      const senders = new Set([...points.keys(), ...coins.keys()]);
      const rows: WealthRow[] = [...senders]
        .map((sender) => {
          const pointValue = points.get(sender) ?? 0;
          const coinValue = coins.get(sender) ?? 0;
          return {
            sender,
            points: pointValue,
            coins: coinValue,
            total: pointValue + coinValue,
          };
        })
        .filter((row) => row.total > 0);
      if (rows.length === 0) {
        reply('本会话还没有积分或鱼币记录。先发 /签到 或 /钓鱼。');
        return;
      }
      rows.sort(
        (left, right) =>
          right.total - left.total || left.sender.localeCompare(right.sender),
      );
      const lines = rows
        .slice(0, TOP)
        .map(
          (row, index) =>
            '  ' +
            (index + 1) +
            '. ' +
            row.sender +
            '：' +
            row.total +
            '（积分 ' +
            row.points +
            ' + 鱼币 ' +
            row.coins +
            '）',
        );
      reply('财富榜（前 ' + Math.min(TOP, rows.length) + ' 名）：\n' + lines.join('\n'));
      return;
    }

    const rows = [...points.entries()]
      .map(([sender, value]) => ({ sender, points: value }))
      .filter((row) => row.points > 0);
    if (rows.length === 0) {
      reply('本会话还没有积分记录。先发 /签到 领积分。');
      return;
    }
    rows.sort(
      (left, right) =>
        right.points - left.points || left.sender.localeCompare(right.sender),
    );
    const lines = rows
      .slice(0, TOP)
      .map((row, index) => '  ' + (index + 1) + '. ' + row.sender + '：' + row.points + ' 分');
    reply('积分排行榜（前 ' + Math.min(TOP, rows.length) + ' 名）：\n' + lines.join('\n'));
  },
};

export default rankFeature;
