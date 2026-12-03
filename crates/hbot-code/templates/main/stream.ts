import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

// 流式/高频模板：先把消息按会话计数，每 10 条回复一次汇总。
export default defineBot({
  async onMessage(ctx) {
    if (await handleBasic(ctx)) return;
    const key = 'stream:' + ctx.conversationId;
    const count = Number((await ctx.kv.get(key)) ?? 0) + 1;
    await ctx.kv.set(key, count, { ttlMs: 3600000 });
    if (count % 10 === 0) {
      reply('本会话已累计 ' + count + ' 条消息。');
    }
  },
});
