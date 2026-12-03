// 一言：本地短句，不接 hitokoto API。
//
// 20 条原创/通用短句，随机抽一条；没有分类、作者和出处查询。
import { reply, type FeatureModule } from 'hbot';

const LINES = [
  '先把手头的事做完，再去担心明天。',
  '慢一点也没关系，方向对就好。',
  '今天也辛苦了，记得喝水。',
  '如果不知道选哪条路，就先走眼前这一步。',
  '休息不是偷懒，是把电量留到下次出发。',
  '不必把每一件事都解释给别人听。',
  '有些答案不是想出来的，是过出来的。',
  '把房间收拾干净，脑子也会跟着清楚一点。',
  '今天的坏运气，到这里就可以结束了。',
  '能好好吃饭、好好睡觉，已经很了不起。',
  '别急着证明自己，先把手上的事做好。',
  '你不是慢，你只是在自己的时区里。',
  '不想说话的时候，安静一会儿也可以。',
  '把喜欢的事留一点到明天，日子会更有盼头。',
  '遇到难事，先拆成三件小事。',
  '别人跑得快，不代表你走的路不对。',
  '今天的云很好看，记得抬头。',
  '允许自己偶尔做得不够好。',
  '真正的休息，是不用向任何人交代。',
  '明天再说的事，今天就先放下。',
];

export const hitokotoFeature: FeatureModule = {
  id: 'hitokoto',
  async onMessage() {
    const line = LINES[Math.floor(Math.random() * LINES.length)] ?? LINES[0];
    if (line === undefined) return;
    reply(line + '\n—— 本地一言（不接 hitokoto API）');
  },
};

export default hitokotoFeature;
