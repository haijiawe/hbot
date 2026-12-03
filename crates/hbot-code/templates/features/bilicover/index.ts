// B 站公开视频封面：只读取公开视频信息里的 `pic`，再交给宿主下载并发图。
//
// 默认关闭。打开前：
// 1. `hbot.json` 的 `capabilities.send` 必须有；
// 2. `permissions.http` 允许 `api.bilibili.com` 与封面域名（B 站当前是 `i1.hdslb.com`，
//    可写成 `*.hdslb.com`）。
//
// 不登录、不读私信/动态、不下载视频。
import { reply, type FeatureModule } from 'hbot';

const MAX_INPUT_CHARS = 200;

interface VideoData {
  bvid?: unknown;
  pic?: unknown;
}

interface ViewResponse {
  code?: unknown;
  message?: unknown;
  data?: VideoData;
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function bvidOf(input: string): string {
  return input.match(/BV[0-9A-Za-z]{10}/)?.[0] ?? '';
}

export const biliCoverFeature: FeatureModule = {
  id: 'bilicover',
  async onMessage(ctx) {
    const input = (ctx.command?.args ?? '').trim().slice(0, MAX_INPUT_CHARS);
    const bvid = bvidOf(input);
    if (bvid === '') {
      reply('用法：/bili封面 BV1GJ411x7h7；只读取公开视频封面，需要 capabilities.send。');
      return;
    }

    try {
      const response = await ctx.http.get(
        'https://api.bilibili.com/x/web-interface/view?bvid=' + encodeURIComponent(bvid),
        {
          timeoutMs: 8000,
          headers: {
            Accept: 'application/json',
            Referer: 'https://www.bilibili.com',
            'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)',
          },
        },
      );
      if (response.status !== 200) {
        reply('B 站视频接口返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as ViewResponse;
      if (data.code !== 0 || data.data === undefined || data.data === null) {
        reply('B 站视频接口返回错误：' + (textOf(data.message, 80) || '未知错误') + '。');
        return;
      }
      const pic = textOf(data.data.pic, 4096);
      if (!/^https?:\/\//i.test(pic)) {
        reply('这条视频没有可用的公开封面地址。');
        return;
      }

      await ctx.sendImage(ctx.conversationId, pic);
    } catch (error) {
      ctx.log('B 站封面发送失败：' + String(error));
      reply(
        '封面发送失败。检查 hbot.json 是否开启 capabilities.send、permissions.http 是否允许 ' +
          'api.bilibili.com 与封面域名（如 i1.hdslb.com）。',
      );
    }
  },
};

export default biliCoverFeature;
