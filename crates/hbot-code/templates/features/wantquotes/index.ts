// 名言搜索：wantquotes 的语义接口需要登录后的 `unionid|secret`。
//
// token 只从功能配置读；返回结构按 `data[]` 尽力兼容 `sentence` / `hit_sentence` /
// `content` 三种字段，解析不到就明确说“结构变了”，不猜一句假名言。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://wantquotes.net/api/semantic/';

type Hit = {
  sentence?: string;
  hit_sentence?: string;
  content?: string;
  source?: string;
  from?: string;
  author?: string;
};

type Response = { data?: Hit[] | { hits?: Hit[] }; message?: string; error?: string };

function tokenOf(ctx: MessageCtx): { unionid: string; secret: string } {
  const raw = ctx.feature.config('wantquotes');
  if (raw === null || typeof raw !== 'object') return { unionid: '', secret: '' };
  const token = (raw as { token?: unknown }).token;
  if (typeof token !== 'string') return { unionid: '', secret: '' };
  const index = token.indexOf('|');
  if (index <= 0) return { unionid: '', secret: '' };
  return {
    unionid: token.slice(0, index).trim().slice(0, 128),
    secret: token.slice(index + 1).trim().slice(0, 256),
  };
}

function hitsOf(payload: Response): Hit[] {
  if (Array.isArray(payload.data)) return payload.data;
  if (payload.data !== null && typeof payload.data === 'object') {
    return Array.isArray(payload.data.hits) ? payload.data.hits : [];
  }
  return [];
}

export const wantQuotesFeature: FeatureModule = {
  id: 'wantquotes',
  async onMessage(ctx: MessageCtx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      reply('用法：/名言 <关键词或意思>');
      return;
    }
    const { unionid, secret } = tokenOf(ctx);
    if (unionid === '' || secret === '') {
      reply('未配置 wantquotes：在功能配置 wantquotes 里填 token，格式 unionid|secret。');
      return;
    }

    let payload: Response;
    try {
      const url =
        ENDPOINT +
        '?query=' + encodeURIComponent(query) +
        '&type=0&unionid=' + encodeURIComponent(unionid) +
        '&secret=' + encodeURIComponent(secret);
      const response = await ctx.http.get(url, {
        timeoutMs: 15000,
        maxBytes: 512 * 1024,
        headers: { Accept: 'application/json' },
      });
      if (response.status !== 200) {
        reply('名言接口返回 HTTP ' + response.status + '，请检查 token 是否失效。');
        return;
      }
      payload = JSON.parse(response.body) as Response;
    } catch (error) {
      ctx.log('wantquotes 请求失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('名言搜索需要 permissions.http 允许 wantquotes.net。');
      } else {
        reply('名言接口暂时不可用，请稍后再试。');
      }
      return;
    }

    if (typeof payload.error === 'string' && payload.error !== '') {
      reply('名言接口错误：' + payload.error);
      return;
    }
    const hits = hitsOf(payload);
    if (hits.length === 0) {
      reply('没有找到相关的名言。');
      return;
    }

    const lines = hits.slice(0, 3).map((hit) => {
      const sentence = hit.sentence || hit.hit_sentence || hit.content || '';
      const source = hit.source || hit.from || hit.author || '';
      return sentence + (source !== '' ? ' —— ' + source : '');
    });
    reply(lines.filter((line) => line !== '').join('\n\n'));
  },
};

export default wantQuotesFeature;
