// 掷骰：纯计算功能包，不碰 KV、不碰网络、不需要平台动作。
//
// 支持 `2d6`、`d20`、`3`（3 个六面骰）；数量 1–20，面数 2–1000。
// 随机数用 Math.random：这是娱乐玩法，不是密码学随机。
import { reply, type FeatureModule } from 'hbot';

const DEFAULT_DICE = 1;
const DEFAULT_SIDES = 6;
const MAX_DICE = 20;
const MAX_SIDES = 1000;

interface Roll {
  count: number;
  sides: number;
}

function parseRoll(args: string): Roll | null {
  const text = args.trim().toLowerCase();
  if (text === '') return { count: DEFAULT_DICE, sides: DEFAULT_SIDES };
  const match = /^(\d{0,2})d(\d{1,4})$/.exec(text);
  if (match) {
    const count = Number(match[1] || '1');
    const sides = Number(match[2]);
    if (count < 1 || count > MAX_DICE || sides < 2 || sides > MAX_SIDES) return null;
    return { count, sides };
  }
  if (/^\d{1,2}$/.test(text)) {
    const count = Number(text);
    if (count < 1 || count > MAX_DICE) return null;
    return { count, sides: DEFAULT_SIDES };
  }
  return null;
}

export const diceFeature: FeatureModule = {
  id: 'dice',
  async onMessage(ctx) {
    const roll = parseRoll(ctx.command?.args ?? '');
    if (roll === null) {
      reply('用法：/roll 2d6、/骰子 d20、/掷骰 3\n数量 1–20，面数 2–1000。');
      return;
    }
    const values = Array.from(
      { length: roll.count },
      () => Math.floor(Math.random() * roll.sides) + 1,
    );
    const total = values.reduce((sum, value) => sum + value, 0);
    const detail = roll.count === 1 ? '' : '（' + values.join(' + ') + '）';
    reply(roll.count + 'd' + roll.sides + ' = ' + total + detail + '。');
  },
};

export default diceFeature;
