import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

// 语音模板的文本骨架：当前宿主没有 ASR/TTS 传输，先把文本回合跑通。
// 接语音时在平台适配器侧补流式音频，不要在这里伪造语音能力。
export default defineBot({
  async onMessage(ctx) {
    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;
    if (await handleBasic(ctx)) return;
    reply('（文本原型）收到：' + text);
  },
});
