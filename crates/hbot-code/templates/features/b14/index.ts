// b14：HBot 自有的 14 位字表编解码，不是 ZeroBot base16384 的兼容实现。
//
// 把每个 UTF-16 码元拆成两个 14 位字表下标，输出两个 CJK 基本区字符；
// 解密按相反方向还原。只做文本变换，不提供 tea 加密，也不保证跨实现互通。
import { reply, type FeatureModule } from 'hbot';

const ALPHABET_START = 0x4e00;
const ALPHABET_SIZE = 0x4000;
const MAX_ENCODE = 200;
const MAX_DECODE = 400;

function symbol(index: number): string {
  return String.fromCharCode(ALPHABET_START + index);
}

function encode(text: string): string {
  let output = '';
  for (let index = 0; index < text.length; index += 1) {
    const unit = text.charCodeAt(index);
    output += symbol(unit >> 2);
    output += symbol(unit & 3);
  }
  return output;
}

function decode(text: string): string {
  if (text.length === 0) return '';
  if (text.length % 2 !== 0) throw new Error('长度不是 2 的倍数');
  let output = '';
  for (let index = 0; index < text.length; index += 2) {
    const high = text.charCodeAt(index) - ALPHABET_START;
    const low = text.charCodeAt(index + 1) - ALPHABET_START;
    if (high < 0 || high >= ALPHABET_SIZE || low < 0 || low >= 4) {
      throw new Error('字表下标越界');
    }
    output += String.fromCharCode((high << 2) | low);
  }
  return output;
}

export const b14Feature: FeatureModule = {
  id: 'b14',
  async onMessage(ctx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/b14加密 一段文字，或 /b14解密 一段密文。');
      return;
    }

    const decoding = ctx.command?.name === 'b14解密';
    if (decoding ? text.length > MAX_DECODE : text.length > MAX_ENCODE) {
      reply('输入过长。加密最多 ' + MAX_ENCODE + ' 个字符，解密最多 ' + MAX_DECODE + ' 个字符。');
      return;
    }

    try {
      reply((decoding ? 'b14解密：' : 'b14加密：') + (decoding ? decode(text) : encode(text)));
    } catch {
      reply('这段密文不是有效的 b14 编码，请检查是否被截断或混入了其他字符。');
    }
  },
};

export default b14Feature;
