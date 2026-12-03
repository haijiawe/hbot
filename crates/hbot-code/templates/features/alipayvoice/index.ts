// 支付宝到账语音：仍是 Google Translate 的公开 TTS，只是把文案固定成到账提示。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://translate.google.com/translate_tts';

function ttsUrl(text: string): string {
  return (
    ENDPOINT +
    '?ie=UTF-8&client=tw-ob&tl=zh-CN&q=' +
    encodeURIComponent(text.replace(/\s+/g, ' ').trim().slice(0, 120))
  );
}

function isConfigurationError(error: unknown): boolean {
  const message = String(error);
  return message.includes('HBOT_HTTP_DENIED') || message.includes('permissions.http');
}

export const alipayVoiceFeature: FeatureModule = {
  id: 'alipayvoice',
  async onMessage(ctx: MessageCtx) {
    const raw = (ctx.command?.args ?? '').trim();
    if (raw === '') {
      reply('用法：/支付宝到账 1000 或 /支付宝到账 工资已到账。');
      return;
    }
    const text = /^\d+(?:\.\d{1,2})?$/.test(raw)
      ? '支付宝到账' + raw + '元'
      : '支付宝到账' + raw;
    try {
      await ctx.sendAudio(ctx.conversationId, ttsUrl(text));
    } catch (error) {
      ctx.log('alipayvoice 发送失败：' + String(error));
      if (isConfigurationError(error)) {
        reply('支付宝语音需要 permissions.http 允许 translate.google.com，并开启 capabilities.send。');
      } else {
        reply('语音生成失败了，请稍后再试。');
      }
    }
  },
};

export default alipayVoiceFeature;
