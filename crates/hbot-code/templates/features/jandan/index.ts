// 煎蛋无聊图：页面已经是 Nuxt SSR，原图直链写在 `img.wangmoyu.com/large/...`
// 或 `img.toto.im/large/...` 的 `<a href>` 里，不需要执行 JS。这里只取图片直链，
// 不解析评论文字；默认关闭，开启即表示接受该站点内容。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const PAGE = 'https://jandan.net/pic';
const IMAGE = /https:\/\/img\.(?:wangmoyu\.com|toto\.im)\/large\/[A-Za-z0-9._-]+\.(?:jpe?g|png|gif|webp)/gi;

export const jandanFeature: FeatureModule = {
  id: 'jandan',
  async onMessage(ctx: MessageCtx) {
    let html: string;
    try {
      const response = await ctx.http.get(PAGE, {
        timeoutMs: 20000,
        maxBytes: 2 * 1024 * 1024,
        headers: {
          Accept: 'text/html',
          'User-Agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/124 Safari/537.36',
        },
      });
      if (response.status !== 200) {
        reply('煎蛋页面返回 HTTP ' + response.status + '，请稍后再试。');
        return;
      }
      html = response.body;
    } catch (error) {
      ctx.log('jandan 请求失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('无聊图需要 permissions.http 允许 jandan.net、img.wangmoyu.com 与 img.toto.im。');
      } else {
        reply('煎蛋页面暂时不可用，请稍后再试。');
      }
      return;
    }

    const unique = Array.from(new Set(html.match(IMAGE) ?? []));
    if (unique.length === 0) {
      reply('这次页面里没有解析到原图，站点结构可能变了。');
      return;
    }
    const url = unique[Math.floor(Math.random() * unique.length)] as string;
    try {
      await ctx.sendImage(ctx.conversationId, url);
    } catch (error) {
      ctx.log('jandan 发图失败：' + String(error));
      reply('图片发送失败：检查 capabilities.send 与 permissions.http 是否允许图片域名。');
    }
  },
};

export default jandanFeature;
