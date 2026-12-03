import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

export default defineBot({
  async onMessage(ctx) {
    if (await handleBasic(ctx)) return;
    reply(`收到：${ctx.text}`);
  },
});
