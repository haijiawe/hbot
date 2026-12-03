import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

// 多智能体模板的单 Bot 骨架：当前宿主没有子智能体编排 API。
// 这里只做关键词路由演示；真正的多 Bot 协作需要在宿主侧新增编排能力。
export default defineBot({
  async onMessage(ctx) {
    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;
    if (await handleBasic(ctx)) return;
    const expert = text.includes('退款') ? '售后' : text.includes('账号') ? '账号' : '通用';
    reply('（单 Bot 路由）转给「' + expert + '」专家处理：' + text);
  },
});
