import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

// Node 跨语言模板：本项目仍是 TS + QuickJS，不生成 Node 运行时。
// 需要 Node 服务时，把它作为外部系统，通过 webhook/HTTP 与本 Bot 对接。
export default defineBot({
  async onMessage(ctx) {
    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;
    if (await handleBasic(ctx)) return;
    reply('（无 Node 依赖）' + text);
  },
});
