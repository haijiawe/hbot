// 文本审核：百度 AI 开放平台 `text_censor/v2`。
//
// 两步：client_credentials 换 access_token，再 POST 文本。key 只从功能配置读；
// 没有配置时明确提示，不拿空 key 去请求。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const TOKEN = 'https://aip.baidubce.com/oauth/2.0/token';
const CENSOR = 'https://aip.baidubce.com/rest/2.0/solution/v1/text_censor/v2/user_defined';

type Config = { apiKey: string; secretKey: string };
type TokenResponse = { access_token?: string; error_description?: string };
type CensorResponse = {
  conclusionType?: number;
  conclusion?: string;
  data?: { msg?: string; hit?: string[] }[];
};

function configOf(ctx: MessageCtx): Config {
  const raw = ctx.feature.config('baiduaudit');
  if (raw === null || typeof raw !== 'object') return { apiKey: '', secretKey: '' };
  const record = raw as { apiKey?: unknown; secretKey?: unknown };
  return {
    apiKey: typeof record.apiKey === 'string' ? record.apiKey.trim().slice(0, 256) : '',
    secretKey:
      typeof record.secretKey === 'string' ? record.secretKey.trim().slice(0, 256) : '',
  };
}

async function accessToken(ctx: MessageCtx, config: Config): Promise<string> {
  const url =
    TOKEN +
    '?grant_type=client_credentials&client_id=' + encodeURIComponent(config.apiKey) +
    '&client_secret=' + encodeURIComponent(config.secretKey);
  const response = await ctx.http.get(url, {
    timeoutMs: 10000,
    maxBytes: 64 * 1024,
    headers: { Accept: 'application/json' },
  });
  if (response.status !== 200) throw new Error('TOKEN_HTTP_' + response.status);
  const payload = JSON.parse(response.body) as TokenResponse;
  if (typeof payload.access_token !== 'string' || payload.access_token === '') {
    throw new Error(payload.error_description ?? 'NO_ACCESS_TOKEN');
  }
  return payload.access_token;
}

export const baiduAuditFeature: FeatureModule = {
  id: 'baiduaudit',
  async onMessage(ctx: MessageCtx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/审核 <文本>');
      return;
    }
    const config = configOf(ctx);
    if (config.apiKey === '' || config.secretKey === '') {
      reply('未配置百度内容审核：在功能配置 baiduaudit 里填 apiKey 与 secretKey。');
      return;
    }

    let payload: CensorResponse;
    try {
      const token = await accessToken(ctx, config);
      const response = await ctx.http.post(
        CENSOR + '?access_token=' + encodeURIComponent(token),
        'text=' + encodeURIComponent(text.slice(0, 2000)),
        {
          contentType: 'application/x-www-form-urlencoded',
          timeoutMs: 15000,
          maxBytes: 256 * 1024,
          headers: { Accept: 'application/json' },
        },
      );
      if (response.status !== 200) {
        reply('内容审核接口返回 HTTP ' + response.status + '，请检查 key 是否有效。');
        return;
      }
      payload = JSON.parse(response.body) as CensorResponse;
    } catch (error) {
      ctx.log('baiduaudit 请求失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('内容审核需要 permissions.http 允许 aip.baidubce.com。');
      } else {
        reply('内容审核暂时不可用，请稍后再试。');
      }
      return;
    }

    const verdict =
      payload.conclusionType === 1
        ? '通过'
        : payload.conclusionType === 2
          ? '疑似违规，建议人工复核'
          : payload.conclusionType === 3
            ? '不通过'
            : (payload.conclusion ?? '未知结论');
    const hits = (payload.data ?? [])
      .map((item) => item.msg ?? '')
      .filter((item) => item !== '')
      .slice(0, 3);
    reply('审核结论：' + verdict + (hits.length > 0 ? '\n命中：' + hits.join('；') : ''));
  },
};

export default baiduAuditFeature;
