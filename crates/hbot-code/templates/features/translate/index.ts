// 翻译：演示 `ctx.ai.complete` 的功能包，不是第二套模型配置。
//
// 这个包默认关闭：打开前先在 `hbot.json` 声明 `capabilities.ai`，否则宿主会拒绝。
// 输入主要是中文就译成英文，否则译成中文；长度上限交给宿主（32768 字节）并在这里先截断。
import { reply, type FeatureModule } from 'hbot';

const MAX_CHARS = 2000;
const CHINESE = /[\u4e00-\u9fff]/;

export const translateFeature: FeatureModule = {
  id: 'translate',
  async onMessage(ctx) {
    const source = (ctx.command?.args ?? '').trim();
    if (source.length === 0) {
      reply('用法：/翻译 一段文本\n中文译成英文，其他语言译成中文。');
      return;
    }
    const text = source.slice(0, MAX_CHARS);
    const target = CHINESE.test(text) ? 'English' : '简体中文';
    try {
      const result = await ctx.ai.complete({
        system:
          '你是翻译。把用户输入翻译成' +
          target +
          '。只输出译文，不要解释、不要加引号、不要保留原文。',
        prompt: text,
        maxTokens: 1024,
        temperature: 0.2,
      });
      reply(result.text.trim() || '模型没有返回译文。');
    } catch (error) {
      ctx.log('翻译失败：' + String(error));
      reply('翻译失败：项目可能没有配置模型，或本次 AI 预算已用尽。');
    }
  },
};

export default translateFeature;
