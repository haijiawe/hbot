// 求签：纯本地随机签文，不接寺院 API、不生成图片。
//
// 这是“抽一支签”的娱乐玩法，不是宗教服务；签文是项目自带文本。
import { reply, type FeatureModule } from 'hbot';

interface Lot {
  level: string;
  text: string;
}

const LOTS: Lot[] = [
  { level: '大吉', text: '想做的事有人接住，适合把计划说出口。' },
  { level: '大吉', text: '一件拖了很久的事会突然有进展，别在最后一刻改方向。' },
  { level: '吉', text: '今天的节奏适合先难后易，上午解决最难的那件。' },
  { level: '吉', text: '会收到一条有用的消息，先确认再行动。' },
  { level: '吉', text: '适合把欠下的人情还掉，哪怕只是一句谢谢。' },
  { level: '中吉', text: '有人愿意帮忙，但需要你先把需求讲清楚。' },
  { level: '中吉', text: '适合整理和复盘，不适合临时开新坑。' },
  { level: '中吉', text: '注意力容易散，关掉一个通知就能好很多。' },
  { level: '小吉', text: '小确幸在饭点和路上，慢一点更容易遇到。' },
  { level: '小吉', text: '今天适合少说一句，多听一会儿。' },
  { level: '小吉', text: '会遇到一个熟悉的旧问题，这次可以换个做法。' },
  { level: '末吉', text: '计划会有小改动，留出缓冲就不慌。' },
  { level: '末吉', text: '先完成再完美，今天不适合反复打磨细节。' },
  { level: '凶', text: '容易在沟通上误会，重要的事尽量落到文字。' },
  { level: '凶', text: '今天不适合做重大决定，睡一觉再想。' },
];

export const omikujiFeature: FeatureModule = {
  id: 'omikuji',
  async onMessage() {
    const index = Math.floor(Math.random() * LOTS.length);
    const lot = LOTS[index] ?? LOTS[0];
    if (lot === undefined) return;
    reply('第 ' + (index + 1) + ' 签 · ' + lot.level + '\n' + lot.text + '\n（本地签文，仅供娱乐）');
  },
};

export default omikujiFeature;
