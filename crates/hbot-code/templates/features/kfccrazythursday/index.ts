// 疯狂星期四：纯文本玩梗，不收款、不接支付、不发图片。
//
// 所有文案都带“玩梗，不收钱”的尾巴，避免被当成真实募资或收款请求。
import { reply, type FeatureModule } from 'hbot';

const LINES = [
  '今天是疯狂星期四，V我50，我请全组喝咖啡，预算还差49。',
  '今天是疯狂星期四，V我50，我把这段代码的注释补完，剩下的靠你想象。',
  '今天是疯狂星期四，V我50，我请产品经理吃鸡翅，顺便把需求聊清楚。',
  '今天是疯狂星期四，V我50，我给自己买个不加班的夜晚。',
  '今天是疯狂星期四，V我50，我请你吃薯条，番茄酱我自己带。',
  '今天是疯狂星期四，V我50，我把周报写成十四行诗。',
  '今天是疯狂星期四，V我50，我替你把待办清单划掉一项。',
  '今天是疯狂星期四，V我50，我请测试同学喝可乐，Bug 先放一放。',
  '今天是疯狂星期四，V我50，我给服务器加个鸡腿，希望它今晚别报警。',
  '今天是疯狂星期四，V我50，我陪你把最后一班地铁坐完。',
  '今天是疯狂星期四，V我50，我把冰箱里最后一瓶可乐让给你。',
  '今天是疯狂星期四，V我50，我们 AA 这顿，剩下的是气氛。',
] as const;

export const kfcCrazyThursdayFeature: FeatureModule = {
  id: 'kfccrazythursday',
  async onMessage() {
    const line = LINES[Math.floor(Math.random() * LINES.length)] ?? LINES[0];
    reply(line + '\n（玩梗，不收钱；真饿了先去吃饭。）');
  },
};

export default kfcCrazyThursdayFeature;
