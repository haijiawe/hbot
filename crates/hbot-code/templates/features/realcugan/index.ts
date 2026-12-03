// 图片超分：走可配置的 Real-CUGAN 兼容服务，不绑定某一家公共接口。
//
// 请求契约（项目内约定，服务端按此实现即可）：
//   POST {endpoint}
//   Content-Type: application/json
//   { "image": "<图片直链>", "scale": 2 }
//   200 -> { "image": "<结果图片直链>" }
// apiKey 存在时加 `Authorization: Bearer <apiKey>`。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

type Config = { endpoint: string; apiKey: string };
type Response = { image?: string; url?: string; error?: string };

function configOf(ctx: MessageCtx): Config {
  const raw = ctx.feature.config('realcugan');
  if (raw === null || typeof raw !== 'object') return { endpoint: '', apiKey: '' };
  const record = raw as { endpoint?: unknown; apiKey?: unknown };
  return {
    endpoint: typeof record.endpoint === 'string' ? record.endpoint.trim().slice(0, 512) : '',
    apiKey: typeof record.apiKey === 'string' ? record.apiKey.trim().slice(0, 512) : '',
  };
}

function imageUrlOf(ctx: MessageCtx): string | undefined {
  const first = ((ctx.command?.args ?? '').trim().split(/\s+/, 1)[0] ?? '');
  if (/^https?:\/\//i.test(first)) return first;
  for (const attachment of ctx.attachments ?? []) {
    if (attachment.kind === 'image' && attachment.url) return attachment.url;
  }
  return undefined;
}

export const realcuganFeature: FeatureModule = {
  id: 'realcugan',
  async onMessage(ctx: MessageCtx) {
    const explicit = ctx.command !== undefined;
    const image = imageUrlOf(ctx);
    if (!image) {
      if (explicit) reply('用法：/超分 <图片直链>；也可以直接发图片。');
      return;
    }
    const config = configOf(ctx);
    if (!/^https?:\/\//i.test(config.endpoint)) {
      reply('未配置超分服务：在功能配置 realcugan 里填 endpoint（Real-CUGAN 兼容的 HTTP JSON 服务）。');
      return;
    }

    let payload: Response;
    try {
      const headers: Record<string, string> = { 'Content-Type': 'application/json' };
      if (config.apiKey !== '') headers.Authorization = 'Bearer ' + config.apiKey;
      const response = await ctx.http.post(
        config.endpoint,
        JSON.stringify({ image, scale: 2 }),
        {
          contentType: 'application/json',
          timeoutMs: 30000,
          maxBytes: 256 * 1024,
          headers,
        },
      );
      if (response.status !== 200) {
        reply('超分服务返回 HTTP ' + response.status + '，请检查 endpoint 与 apiKey。');
        return;
      }
      payload = JSON.parse(response.body) as Response;
    } catch (error) {
      ctx.log('realcugan 请求失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('超分需要 permissions.http 允许你配置的 endpoint 域名。');
      } else {
        reply('超分服务暂时不可用，请稍后再试。');
      }
      return;
    }

    if (typeof payload.error === 'string' && payload.error !== '') {
      reply('超分失败：' + payload.error);
      return;
    }
    const result = payload.image || payload.url || '';
    if (!/^https?:\/\//i.test(result)) {
      reply('超分服务没有返回图片直链（字段应为 image 或 url）。');
      return;
    }
    try {
      await ctx.sendImage(ctx.conversationId, result);
    } catch (error) {
      ctx.log('realcugan 发图失败：' + String(error));
      reply('超分完成但发送失败：检查 capabilities.send 与结果图片域名授权。');
    }
  },
};

export default realcuganFeature;
