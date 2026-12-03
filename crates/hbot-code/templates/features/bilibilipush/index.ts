// B 站动态：`x/polymer/web-dynamic/v1/feed/space`。
//
// 这个接口无 Cookie 时返回 412；Cookie 只从功能配置读，不写进代码。输出文字与
// 动态链接，不下载图片（图片域名还需要额外授权，默认不做）。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://api.bilibili.com/x/polymer/web-dynamic/v1/feed/space';

type DynamicModule = {
  module_author?: { name?: string; pub_time?: string };
  module_dynamic?: { desc?: { text?: string } };
};
type Item = { id_str?: string; modules?: DynamicModule };
type Response = { code?: number; message?: string; data?: { items?: Item[] } };

type Config = { cookie: string; uid: string };

function configOf(ctx: MessageCtx): Config {
  const raw = ctx.feature.config('bilibilipush');
  if (raw === null || typeof raw !== 'object') return { cookie: '', uid: '' };
  const record = raw as { cookie?: unknown; uid?: unknown };
  return {
    cookie: typeof record.cookie === 'string' ? record.cookie.trim().slice(0, 4096) : '',
    uid: typeof record.uid === 'string' ? record.uid.trim().slice(0, 32) : '',
  };
}

export const bilibiliPushFeature: FeatureModule = {
  id: 'bilibilipush',
  async onMessage(ctx: MessageCtx) {
    const config = configOf(ctx);
    const argument = (ctx.command?.args ?? '').trim();
    const uid = argument !== '' ? argument : config.uid;
    if (!/^\d{1,20}$/.test(uid)) {
      reply('用法：/b站动态 <UP 主 UID>；或在功能配置 bilibilipush 里设默认 uid。');
      return;
    }
    if (config.cookie === '') {
      reply('未配置 B 站 Cookie：在功能配置 bilibilipush 里填 cookie（接口无 Cookie 会返回 412）。');
      return;
    }

    let payload: Response;
    try {
      const response = await ctx.http.get(
        ENDPOINT + '?host_mid=' + encodeURIComponent(uid) + '&offset=',
        {
          timeoutMs: 15000,
          maxBytes: 512 * 1024,
          headers: {
            Accept: 'application/json',
            Cookie: config.cookie,
            Referer: 'https://space.bilibili.com/' + uid + '/dynamic',
          },
        },
      );
      if (response.status !== 200) {
        reply('B 站接口返回 HTTP ' + response.status + '，请检查 Cookie 是否失效。');
        return;
      }
      payload = JSON.parse(response.body) as Response;
    } catch (error) {
      ctx.log('bilibilipush 请求失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('B 站动态需要 permissions.http 允许 api.bilibili.com。');
      } else {
        reply('B 站接口暂时不可用，请稍后再试。');
      }
      return;
    }

    if (payload.code !== 0) {
      reply('B 站返回错误：' + (payload.message ?? String(payload.code)) + '（Cookie 可能已失效）。');
      return;
    }
    const items = payload.data?.items ?? [];
    if (items.length === 0) {
      reply('这个 UP 主最近没有动态。');
      return;
    }

    const lines = items.slice(0, 3).map((item) => {
      const author = item.modules?.module_author?.name ?? 'UP 主';
      const time = item.modules?.module_author?.pub_time ?? '';
      const text = (item.modules?.module_dynamic?.desc?.text ?? '').replace(/\s+/g, ' ').trim();
      const link = item.id_str ? 'https://t.bilibili.com/' + item.id_str : '';
      return (
        author + (time !== '' ? ' · ' + time : '') + '\n' +
        (text !== '' ? text.slice(0, 300) : '（无文字动态）') +
        (link !== '' ? '\n' + link : '')
      );
    });
    reply(lines.join('\n\n'));
  },
};

export default bilibiliPushFeature;
