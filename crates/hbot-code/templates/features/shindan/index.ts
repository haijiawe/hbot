// 占卜：Shindanmaker 页面无浏览器 Cookie 时返回 403，且结果需要 POST token。
//
// 所以默认走本地确定性占卜（同一个人同一天结果稳定），配置 `endpoint` 后改走
// 用户自己的 Shindanmaker 兼容服务：GET `{endpoint}?id=<shindanId>&name=<name>`，
// 返回 `{title,result}` 或纯文本。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

type Config = { endpoint: string; shindanId: string };
type Response = { title?: string; result?: string };

const TITLES = ['今日成分', '群友相性', '摸鱼指数', '幸运关键词'];
const RESULTS = [
  '70% 的咖啡因、20% 的拖延、10% 的灵感。',
  '适合和最近没说话的人聊两句。',
  '摸鱼指数 88，建议把最难的活留到明天。',
  '幸运关键词：先做五分钟。',
  '今天会被一个很小的问题卡住，然后突然想通。',
  '适合整理收藏夹，不适合清理聊天记录。',
];

function configOf(ctx: MessageCtx): Config {
  const raw = ctx.feature.config('shindan');
  if (raw === null || typeof raw !== 'object') return { endpoint: '', shindanId: '1027192' };
  const record = raw as { endpoint?: unknown; shindanId?: unknown };
  return {
    endpoint: typeof record.endpoint === 'string' ? record.endpoint.trim().slice(0, 512) : '',
    shindanId:
      typeof record.shindanId === 'string' && /^\d{1,12}$/.test(record.shindanId.trim())
        ? record.shindanId.trim()
        : '1027192',
  };
}

function hash(text: string): number {
  let value = 2166136261;
  for (let index = 0; index < text.length; index += 1) {
    value ^= text.charCodeAt(index);
    value = Math.imul(value, 16777619);
  }
  return value >>> 0;
}

export const shindanFeature: FeatureModule = {
  id: 'shindan',
  async onMessage(ctx: MessageCtx) {
    const argument = (ctx.command?.args ?? '').trim();
    if (argument === '') {
      reply('用法：/占卜 <名字>');
      return;
    }
    const config = configOf(ctx);

    if (/^https?:\/\//i.test(config.endpoint)) {
      let payload: Response;
      try {
        const url =
          config.endpoint +
          (config.endpoint.includes('?') ? '&' : '?') +
          'id=' + encodeURIComponent(config.shindanId) +
          '&name=' + encodeURIComponent(argument.slice(0, 40));
        const response = await ctx.http.get(url, {
          timeoutMs: 20000,
          maxBytes: 256 * 1024,
          headers: { Accept: 'application/json, text/plain' },
        });
        if (response.status !== 200) {
          reply('占卜服务返回 HTTP ' + response.status + '，请检查 endpoint。');
          return;
        }
        try {
          payload = JSON.parse(response.body) as Response;
        } catch {
          reply(response.body.trim().slice(0, 1000));
          return;
        }
      } catch (error) {
        ctx.log('shindan 请求失败：' + String(error));
        if (String(error).includes('HBOT_HTTP_DENIED')) {
          reply('占卜需要 permissions.http 允许你配置的 endpoint 域名。');
        } else {
          reply('占卜服务暂时不可用，请稍后再试。');
        }
        return;
      }
      const title = payload.title ?? '占卜结果';
      const result = payload.result ?? '';
      reply('《' + title + '》\n' + (result !== '' ? result : '服务没有返回 result 字段。'));
      return;
    }

    const date = new Date(ctx.receivedAt + 8 * 60 * 60 * 1000);
    const day =
      date.getUTCFullYear() + '-' + (date.getUTCMonth() + 1) + '-' + date.getUTCDate();
    const seed = hash(ctx.senderId + '|' + argument + '|' + day);
    reply(
      '《' + TITLES[seed % TITLES.length] + '》（本地占卜）\n' +
        argument + '：' + RESULTS[(seed >>> 8) % RESULTS.length],
    );
  },
};

export default shindanFeature;
