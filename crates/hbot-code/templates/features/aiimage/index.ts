// AI 画图：默认用 Pollinations 的公开 GET 图片端点，可换成自建服务。
//
// 这里不发 HTTP 请求：把 URL 直接交给 `ctx.sendImage`，由宿主下载并校验图片 MIME。
// Pollinations 偶尔 503，失败时明确说“上游不可用”，不返回一张假图。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const DEFAULT_ENDPOINT = 'https://image.pollinations.ai/prompt/';

function endpointOf(ctx: MessageCtx): string {
  const raw = ctx.feature.config('aiimage');
  if (raw !== null && typeof raw === 'object') {
    const endpoint = (raw as { endpoint?: unknown }).endpoint;
    if (typeof endpoint === 'string' && /^https?:\/\//i.test(endpoint.trim())) {
      return endpoint.trim().slice(0, 512);
    }
  }
  return DEFAULT_ENDPOINT;
}

export const aiImageFeature: FeatureModule = {
  id: 'aiimage',
  async onMessage(ctx: MessageCtx) {
    const prompt = (ctx.command?.args ?? '').trim();
    if (prompt === '') {
      reply('用法：/画图 <提示词>');
      return;
    }
    const base = endpointOf(ctx);
    const url =
      base +
      (base.includes('?') ? '&' : '?') +
      'width=768&height=768&nologo=true&prompt=' +
      encodeURIComponent(prompt.slice(0, 500));
    // 自建服务可能要求把 prompt 放在路径里；默认端点与常见的 `${endpoint}${prompt}` 都兼容。
    const finalUrl = base === DEFAULT_ENDPOINT ? base + encodeURIComponent(prompt.slice(0, 500)) + '?width=768&height=768&nologo=true' : url;
    try {
      await ctx.sendImage(ctx.conversationId, finalUrl);
    } catch (error) {
      ctx.log('aiimage 发图失败：' + String(error));
      reply('画图失败：上游可能限流或返回了非图片。检查 capabilities.send 和 aiimage.endpoint。');
    }
  },
};

export default aiImageFeature;
