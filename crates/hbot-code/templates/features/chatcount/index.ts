// 发言统计：只读本会话最近 50 条历史，统计发言数与活跃时间跨度。
//
// 不做全量持久化计数：`ctx.history` 的上限是 50，超过就不是“最近”而是猜测。
// 所以这里明确写“最近 50 条”，不把局部统计说成全量排行。
import { reply, type FeatureModule } from 'hbot';

const LIMIT = 50;
const TOP = 10;

function formatSpan(ms: number): string {
  const minutes = Math.max(0, Math.floor(ms / 60000));
  if (minutes < 1) return '不到 1 分钟';
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return hours > 0 ? hours + ' 小时 ' + rest + ' 分钟' : minutes + ' 分钟';
}

export const chatcountFeature: FeatureModule = {
  id: 'chatcount',
  async onMessage(ctx) {
    const rows = await ctx.history(LIMIT);
    const inbound = rows.filter(
      (row) => row.direction === 'inbound' && row.senderId !== '',
    );
    const counts: Record<string, number> = {};
    for (const row of inbound) {
      counts[row.senderId] = (counts[row.senderId] ?? 0) + 1;
    }

    const entries = Object.entries(counts);
    if (entries.length === 0) {
      reply('最近 ' + LIMIT + ' 条消息里还没有可统计的发言。');
      return;
    }

    const times = inbound
      .map((row) => row.at)
      .filter((value) => Number.isFinite(value));
    const span =
      times.length >= 2 ? Math.max(...times) - Math.min(...times) : 0;

    entries.sort((left, right) => right[1] - left[1] || left[0].localeCompare(right[0]));
    const lines = entries.slice(0, TOP).map(([sender, count], index) => {
      return '  ' + (index + 1) + '. ' + sender + '：' + count + ' 条';
    });
    reply(
      '最近 ' +
        rows.length +
        ' 条消息的发言统计（只统计用户消息，' +
        entries.length +
        ' 位用户，活跃跨度 ' +
        formatSpan(span) +
        '，最多显示前 ' +
        TOP +
        '）：\n' +
        lines.join('\n'),
    );
  },
};

export default chatcountFeature;
