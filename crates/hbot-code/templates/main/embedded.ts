import { defineBot, reply } from 'hbot';

// 嵌入模板：按会话前缀演示租户隔离；真实多租户配额要在宿主侧实现。
export default defineBot({
  async onMessage(ctx) {
    const tenant = (ctx.conversationId ?? 'default').split(':')[0];
    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;
    reply('[' + tenant + '] ' + text);
  },
});
