// 文字反转：按 Unicode 字符倒序，纯字符串操作。
//
// `Array.from` 按码点切分，避免把 emoji 的代理对拆成两个坏字符；
// 组合字符（如 emoji 肤色、重音符号）不保证保持视觉上的单字，这是文本反转的边界。
import { reply, type FeatureModule } from 'hbot';

const MAX_CHARS = 200;

export const chrevFeature: FeatureModule = {
  id: 'chrev',
  async onMessage(ctx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/反转 一段文字');
      return;
    }

    const chars = Array.from(text);
    if (chars.length > MAX_CHARS) {
      reply('最多反转 ' + MAX_CHARS + ' 个字符。');
      return;
    }
    reply(chars.reverse().join(''));
  },
};

export default chrevFeature;
