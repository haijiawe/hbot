// SauceNAO 以图搜图：GET `search.php?output_type=2`，只读公开结果。
//
// API key 只从 `ctx.feature.config('saucenao')` 读，不写进代码；没有 key 时明确
// 提示配置，不拿匿名请求去撞 403。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://saucenao.com/search.php';

type ResultHeader = { similarity?: string | number; index_id?: number };
type ResultData = {
  material?: string;
  characters?: string;
  source?: string;
  title?: string;
  ext_urls?: string[];
};
type Result = { header?: ResultHeader; data?: ResultData };
type Response = { header?: { status?: number; message?: string }; results?: Result[] };

function imageUrlOf(ctx: MessageCtx): string | undefined {
  const first = ((ctx.command?.args ?? '').trim().split(/\s+/, 1)[0] ?? '');
  if (/^https?:\/\//i.test(first)) return first;
  for (const attachment of ctx.attachments ?? []) {
    if (attachment.kind === 'image' && attachment.url) return attachment.url;
  }
  return undefined;
}

function apiKeyOf(ctx: MessageCtx): string {
  const raw = ctx.feature.config('saucenao');
  if (raw === null || typeof raw !== 'object') return '';
  const key = (raw as { apiKey?: unknown }).apiKey;
  return typeof key === 'string' ? key.trim().slice(0, 256) : '';
}

function percent(value: unknown): number {
  const number = typeof value === 'string' ? Number.parseFloat(value) : value;
  return typeof number === 'number' && Number.isFinite(number) ? number : 0;
}

export const sauceNaoFeature: FeatureModule = {
  id: 'saucenao',
  async onMessage(ctx: MessageCtx) {
    const explicit = ctx.command !== undefined;
    const url = imageUrlOf(ctx);
    if (!url) {
      if (explicit) reply('用法：/saucenao <图片直链>；也可以直接发图片。');
      return;
    }
    const apiKey = apiKeyOf(ctx);
    if (apiKey === '') {
      reply('未配置 SauceNAO：在功能配置 saucenao 里填 apiKey（不要写进项目代码）。');
      return;
    }

    let payload: Response;
    try {
      const request =
        ENDPOINT +
        '?output_type=2&numres=3&db=999&api_key=' + encodeURIComponent(apiKey) +
        '&url=' + encodeURIComponent(url);
      const response = await ctx.http.get(request, {
        timeoutMs: 20000,
        maxBytes: 512 * 1024,
        headers: { Accept: 'application/json' },
      });
      if (response.status !== 200) {
        if (explicit) reply('SauceNAO 返回 HTTP ' + response.status + '，请稍后再试。');
        return;
      }
      payload = JSON.parse(response.body) as Response;
    } catch (error) {
      ctx.log('saucenao 请求失败：' + String(error));
      if (explicit) {
        if (String(error).includes('HBOT_HTTP_DENIED')) {
          reply('SauceNAO 需要 permissions.http 允许 saucenao.com。');
        } else {
          reply('SauceNAO 暂时不可用，请稍后再试。');
        }
      }
      return;
    }

    if (payload.header?.status !== 0) {
      if (explicit) reply('SauceNAO 错误：' + (payload.header?.message ?? '未知错误'));
      return;
    }
    const results = (payload.results ?? []).filter(
      (result) => percent(result.header?.similarity) >= 50,
    );
    if (results.length === 0) {
      if (explicit) reply('没有找到相似度足够高的出处（阈值 50%）。');
      return;
    }

    const lines = results.slice(0, 3).map((result) => {
      const data = result.data ?? {};
      const title = data.title || data.material || '未知作品';
      const characters = data.characters ? '｜' + data.characters : '';
      const source = data.source ? '｜' + data.source : '';
      const link = data.ext_urls?.[0] ?? '';
      return (
        Math.round(percent(result.header?.similarity)) + '% 《' + title + '》' +
        characters + source + (link !== '' ? '\n' + link : '')
      );
    });
    reply(lines.join('\n\n'));
  },
};

export default sauceNaoFeature;
