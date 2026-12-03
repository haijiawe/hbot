// 日语朗读：Google Translate TTS 的 `tl=ja`。只做朗读，不做翻译。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://translate.google.com/translate_tts';
const MAX_CHARS = 180;

function ttsUrl(text: string): string {
  return (
    ENDPOINT +
    '?ie=UTF-8&client=tw-ob&tl=ja&q=' +
    encodeURIComponent(text.replace(/\s+/g, ' ').trim().slice(0, MAX_CHARS))
  );
}

function isConfigurationError(error: unknown): boolean {
  const message = String(error);
  return message.includes('HBOT_HTTP_DENIED') || message.includes('permissions.http');
}

export const jpRoomFeature: FeatureModule = {
  id: 'jptingroom',
  async onMessage(ctx: MessageCtx) {
    const text = (ctx.command?.args ?? '').trim().slice(0, MAX_CHARS);
    if (text === '') {
      reply('用法：/日语 <要念的日文>，例如 /日语 こんにちは。');
      return;
    }
    try {
      await ctx.sendAudio(ctx.conversationId, ttsUrl(text));
    } catch (error) {
      ctx.log('jptingroom 发送失败：' + String(error));
      if (isConfigurationError(error)) {
        reply('日语朗读需要 permissions.http 允许 translate.google.com，并开启 capabilities.send。');
      } else {
        reply('语音生成失败了，请稍后再试。');
      }
    }
  },
};

export default jpRoomFeature;
