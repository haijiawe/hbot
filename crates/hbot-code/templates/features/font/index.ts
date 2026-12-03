// 文字转图片：用 placehold.co 的公开 PNG 端点把文本渲染成图。
//
// 这不是原 ZeroBot `font` 的本地字体渲染：宿主没有字体资产，也不做图片合成；
// 这里只保证“输入文本 → 输出一张带这段文字的 PNG”这个可观察行为。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const MAX_CHARS = 60;

function imageUrl(text: string): string {
  const query = encodeURIComponent(text.slice(0, MAX_CHARS));
  return 'https://placehold.co/800x400/png?text=' + query;
}

function isConfigurationError(error: unknown): boolean {
  const message = String(error);
  return message.includes('HBOT_HTTP_DENIED') || message.includes('permissions.http');
}

export const fontFeature: FeatureModule = {
  id: 'font',
  async onMessage(ctx: MessageCtx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/文字图 <要渲染的文字>（最多 60 字）。');
      return;
    }
    try {
      await ctx.sendImage(ctx.conversationId, imageUrl(text));
    } catch (error) {
      ctx.log('font 发送失败：' + String(error));
      if (isConfigurationError(error)) {
        reply('文字图需要 permissions.http 允许 placehold.co，并开启 capabilities.send。');
      } else {
        reply('图片生成失败了，请稍后再试。');
      }
    }
  },
};

export default fontFeature;
