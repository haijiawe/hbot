// 订阅清单：记录本会话要追的 RSS / 关键词，不自己抓取。
//
// 抓取交给同 bundle 里的 `rss` / `bilibilipush` / `github` 包；这里只做
// 订阅列表的增删查，避免再写一套 HTTP 抓取和解析。
import { reply, type FeatureModule } from 'hbot';

const MAX_SUBSCRIPTIONS = 20;
const MAX_SOURCE_CHARS = 300;

interface Subscription {
  source: string;
  at: number;
}

function subscriptionsOf(value: unknown): Subscription[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Subscription => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Subscription>;
    return typeof item.source === 'string' && typeof item.at === 'number';
  });
}

export const feedFeature: FeatureModule = {
  id: 'feed',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = 'feed:subs:' + ctx.conversationId;

    if (name === '订阅源') {
      if (args.length === 0) {
        reply('用法：/订阅源 <RSS 地址或关键词>。抓取用 /rss、/b站动态、/github。');
        return;
      }
      const rows = subscriptionsOf(await ctx.kv.get(key));
      if (rows.length >= MAX_SUBSCRIPTIONS) {
        reply('订阅最多 ' + MAX_SUBSCRIPTIONS + ' 条，先取消几条。');
        return;
      }
      if (rows.some((row) => row.source === args)) {
        reply('已经订阅过：' + args + '。');
        return;
      }
      rows.push({ source: args.slice(0, MAX_SOURCE_CHARS), at: ctx.receivedAt });
      await ctx.kv.set(key, rows);
      reply('已订阅：' + args + '。当前 ' + rows.length + ' 条。');
      return;
    }

    if (name === '取消订阅源') {
      const index = Number(args);
      const rows = subscriptionsOf(await ctx.kv.get(key));
      if (!Number.isInteger(index) || index < 1 || index > rows.length) {
        reply('用法：/取消订阅源 <序号>。先发 /订阅列表 看序号。');
        return;
      }
      const [removed] = rows.splice(index - 1, 1);
      await ctx.kv.set(key, rows);
      reply('已取消：' + (removed?.source ?? '') + '。还剩 ' + rows.length + ' 条。');
      return;
    }

    if (name === '订阅列表') {
      const rows = subscriptionsOf(await ctx.kv.get(key));
      if (rows.length === 0) {
        reply('还没有订阅。发 /订阅源 <地址或关键词> 添加。');
        return;
      }
      const lines = rows.map((row, index) => '  ' + (index + 1) + '. ' + row.source);
      reply('订阅列表（' + rows.length + ' 条）：\n' + lines.join('\n'));
      return;
    }

    if (name === '今日摘要') {
      const rows = subscriptionsOf(await ctx.kv.get(key));
      if (rows.length === 0) {
        reply('还没有订阅源。先发 /订阅源 <地址或关键词>。');
        return;
      }
      const lines = rows.map((row, index) => '  ' + (index + 1) + '. ' + row.source);
      reply(
        '今天的订阅清单：\n' +
          lines.join('\n') +
          '\n抓取用 /rss <地址> 或对应平台命令；定时推送需要平台管理员配置 jobs/timer。',
      );
    }
  },
};

export default feedFeature;
