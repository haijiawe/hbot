import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';

// 实时环境模板：当前宿主只有消息驱动，没有传感器/设备实时流。
// 设备能力需要用户逐项授权，不能因为选了模板就默认打开。
export default defineBot({
  async onMessage(ctx) {
    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;
    if (await handleBasic(ctx)) return;
    reply('（消息驱动原型）' + text);
  },
});
