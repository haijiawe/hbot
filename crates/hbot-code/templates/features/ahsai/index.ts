// 阿黑语音：中文 TTS 走 Google Translate 的公开 `translate_tts` 端点，再把音频 URL
// 交给宿主下载、校验 `audio/*` 并发出。包本身不合成音频，也不缓存字节。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://translate.google.com/translate_tts';
const MAX_CHARS = 180;

function ttsUrl(text: string): string {
  const query = encodeURIComponent(text.replace(/\s+/g, ' ').trim().slice(0, MAX_CHARS));
  return ENDPOINT + '?ie=UTF-8&client=tw-ob&tl=zh-CN&q=' + query;
}

function isConfigurationError(error: unknown): boolean {
  const message = String(error);
  return message.includes('HBOT_HTTP_DENIED') || message.includes('permissions.http');
}

export const ahsaiFeature: FeatureModule = {
  id: 'ahsai',
  async onMessage(ctx: MessageCtx) {
    const text = (ctx.command?.args ?? '').trim().slice(0, MAX_CHARS);
    if (text === '') {
      reply('用法：/阿黑说 <要念的中文>，例如 /阿黑说 今天也要开心。');
      return;
    }
    try {
      await ctx.sendAudio(ctx.conversationId, ttsUrl(text));
    } catch (error) {
      ctx.log('ahsai 语音发送失败：' + String(error));
      if (isConfigurationError(error)) {
        reply('阿黑语音需要 permissions.http 允许 translate.google.com，并开启 capabilities.send。');
      } else {
        reply('语音生成失败了，请稍后再试。');
      }
    }
  },
};

export default ahsaiFeature;
