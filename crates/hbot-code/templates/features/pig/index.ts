// 猪猪表情：用内置 ASCII 图案代替原插件已失效的 pig_data.json + assets 图片包。
//
// 上游 `plugin/pig/pig_data.json` 与 `assets/1.png` 在 GitHub raw 上都是 404；
// 这里不伪造原素材，只保留“随机来一张猪猪”的可观察行为。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const PIGS = [
  '　　　　∧＿∧\n' +
    '　　　 ( ˘ω˘ )\n' +
    '　　　 /　 づ♡\n' +
    '　　 しーＪ',
  '　 ∧＿∧\n' +
    '　(｡･ω･｡)つ━☆・*。\n' +
    '　⊂　　 ノ 　　　・゜+.\n' +
    '　 しーＪ　　　°。+ *´¨)',
  '　　 ＿＿\n' +
    '　／　 　＼\n' +
    '／　 ⌒　⌒ ＼\n' +
    '|　　(・ω・)　 |\n' +
    '＼　　＿＿　／',
];

const LINES = [
  '猪猪今天也要开心。',
  '猪猪说：先吃饭，再想难题。',
  '猪猪拍了拍你，并留下一个圆滚滚的背影。',
  '猪猪不懂，但猪猪大受震撼。',
  '今日份猪猪已送达，请注意查收。',
];

export const pigFeature: FeatureModule = {
  id: 'pig',
  async onMessage(ctx: MessageCtx) {
    const art = PIGS[Math.floor(Math.random() * PIGS.length)] as string;
    const line = LINES[Math.floor(Math.random() * LINES.length)] as string;
    reply(art + '\n' + line);
  },
};

export default pigFeature;
