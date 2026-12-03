// AI 语音回复：文本由 `ctx.ai.complete` 生成，语音由 Google Translate 公开 TTS 念出。
// 这不是语音转文字：入站仍然是文本，出站是语音。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://translate.google.com/translate_tts';

function ttsUrl(text: string): string {
  return (
    ENDPOINT +
    '?ie=UTF-8&client=tw-ob&tl=zh-CN&q=' +
    encodeURIComponent(text.replace(/\s+/g, ' ').trim().slice(0, 180))
  );
}

function isConfigurationError(error: unknown): boolean {
  const message = String(error);
  return (
    message.includes('HBOT_HTTP_DENIED') ||
    message.includes('permissions.http') ||
    message.includes('HBOT_AI_')
  );
}

export const aiRecordFeature: FeatureModule = {
  id: 'airecord',
  async onMessage(ctx: MessageCtx) {
    const prompt = (ctx.command?.args ?? '').trim();
    if (prompt === '') {
      reply('用法：/语音回复 <话题或问题>，我会先回一句短话，再把它念出来。');
      return;
    }

    let text = '';
    try {
      const result = await ctx.ai.complete({
        system: '你是群聊里的短句助手。回答口语化、不超过 60 个字，不要用列表。',
        prompt: prompt.slice(0, 500),
        maxTokens: 120,
        temperature: 0.7,
      });
      text = result.text.trim();
    } catch (error) {
      ctx.log('airecord 模型调用失败：' + String(error));
      reply('AI 暂时不可用：检查 hbot.json 的 capabilities.ai 与模型配置。');
      return;
    }
    if (text === '') {
      reply('模型没有生成内容，请换个说法再试。');
      return;
    }

    reply(text);
    try {
      await ctx.sendAudio(ctx.conversationId, ttsUrl(text));
    } catch (error) {
      ctx.log('airecord 语音发送失败：' + String(error));
      if (isConfigurationError(error)) {
        reply('语音部分需要 permissions.http 允许 translate.google.com，并开启 capabilities.send。');
      }
    }
  },
};

export default aiRecordFeature;
