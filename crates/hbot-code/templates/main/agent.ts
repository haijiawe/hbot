import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

export default defineBot({
  async onMessage(ctx) {
    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;
    if (await handleBasic(ctx)) return;
    try {
      const result = await ctx.ai.complete({
        system: '你是任务助手。把任务拆成最多 3 个可执行步骤，每步写清输入、动作、验收。',
        prompt: text,
        maxTokens: 320,
        temperature: 0.3,
      });
      reply(result.text.trim());
    } catch (error) {
      ctx.log('任务拆解失败：' + (error as Error).message);
      reply('模型暂时不可用，先把任务原文记下来。');
    }
  },
});
