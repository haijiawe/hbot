// 二次元安全图：Danbooru/Konachan 的公开 API 对非浏览器客户端返回 403 Cloudflare
// 挑战，改用 nekos.best 的 SFW 端点。该端点只提供全年龄猫娘图，不接 NSFW 分类。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://nekos.best/api/v2/neko';

type NekoResponse = {
  results?: Array<{ url?: string; artist_name?: string; source_url?: string }>;
};

export const danbooruFeature: FeatureModule = {
  id: 'danbooru',
  async onMessage(ctx: MessageCtx) {
    let imageUrl: string | undefined;
    try {
      const response = await ctx.http.get(ENDPOINT, {
        timeoutMs: 15000,
        maxBytes: 256 * 1024,
        headers: { Accept: 'application/json' },
      });
      if (response.status !== 200) {
        reply('图库返回 HTTP ' + response.status + '，请稍后再试。');
        return;
      }
      const parsed = JSON.parse(response.body) as NekoResponse;
      const result = parsed.results?.[0];
      if (result && typeof result.url === 'string' && /^https:\/\//i.test(result.url)) {
        imageUrl = result.url;
      }
    } catch (error) {
      ctx.log('danbooru 请求失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('图库需要 permissions.http 允许 nekos.best。');
      } else {
        reply('图库暂时不可用，请稍后再试。');
      }
      return;
    }

    if (!imageUrl) {
      reply('图库这次没有返回图片，请稍后再试。');
      return;
    }
    try {
      await ctx.sendImage(ctx.conversationId, imageUrl);
    } catch (error) {
      ctx.log('danbooru 发图失败：' + String(error));
      reply('图片发送失败：检查 capabilities.send 与 permissions.http 是否允许图片域名。');
    }
  },
};

export default danbooruFeature;
