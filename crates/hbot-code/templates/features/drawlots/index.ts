// 多功能抽签：纯随机文本，不读 KV、不发图片。
//
// `/抽签` 抽一支，`/抽签 3` 抽三支（1–5 支，允许重复）。
// 和 omikuji 的区别是：这里只给简短签语，不做寺院签文叙事。
import { reply, type FeatureModule } from 'hbot';

const MAX_DRAWS = 5;
const LOTS = [
  { level: '上上', text: '适合把最重要的事往前推，今天容易有进展。' },
  { level: '上上', text: '会收到一个好消息，先把手头的事收个尾。' },
  { level: '上', text: '适合主动开口，别人比你想的更好说话。' },
  { level: '上', text: '今天的好运在细节里，慢一点反而更快。' },
  { level: '中上', text: '计划会有小调整，留出缓冲就不慌。' },
  { level: '中上', text: '适合整理和复盘，不适合临时开新坑。' },
  { level: '中', text: '按部就班就好，不必证明什么。' },
  { level: '中', text: '会遇到一个熟悉的旧问题，这次可以换个做法。' },
  { level: '中下', text: '沟通容易有偏差，重要的事尽量落到文字。' },
  { level: '中下', text: '今天不适合冲动决定，睡一觉再想。' },
  { level: '下', text: '先照顾好自己的节奏，别被别人的进度带着跑。' },
  { level: '下下', text: '适合休息和收尾，硬推反而容易返工。' },
];

function drawsOf(args: string): number | null {
  const raw = args.trim();
  if (raw === '') return 1;
  if (!/^\d+$/.test(raw)) return null;
  const count = Number(raw);
  if (!Number.isInteger(count) || count < 1 || count > MAX_DRAWS) return null;
  return count;
}

export const drawlotsFeature: FeatureModule = {
  id: 'drawlots',
  async onMessage(ctx) {
    const count = drawsOf(ctx.command?.args ?? '');
    if (count === null) {
      reply('用法：/抽签 或 /抽签 3（1–' + MAX_DRAWS + ' 支）。');
      return;
    }

    const lines: string[] = [];
    for (let index = 0; index < count; index += 1) {
      const lot = LOTS[Math.floor(Math.random() * LOTS.length)] ?? LOTS[0];
      if (lot === undefined) continue;
      lines.push('  第 ' + (index + 1) + ' 支：' + lot.level + ' · ' + lot.text);
    }
    reply('抽签结果（' + count + ' 支）：\n' + lines.join('\n'));
  },
};

export default drawlotsFeature;
