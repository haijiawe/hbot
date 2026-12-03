// baseamasiro：用 U+0900–U+093F 的 64 个天城文码位做可逆文本编码。
//
// 每个 UTF-16 码元拆成 6+6+4 位，写成 3 个天城文字符；解密去掉填充位。
// 这是 HBot 自有的码位表，不是梵语转写，也不与 ZeroBot 的 base天城文/TEA 互通。
import { reply, type FeatureModule } from 'hbot';

const ALPHABET_START = 0x0900;
const ALPHABET_SIZE = 64;
const MAX_ENCODE = 200;
const MAX_DECODE = 600;

function symbol(index: number): string {
  return String.fromCharCode(ALPHABET_START + index);
}

function encode(text: string): string {
  let output = '';
  for (let index = 0; index < text.length; index += 1) {
    const unit = text.charCodeAt(index);
    output += symbol((unit >> 10) & 63);
    output += symbol((unit >> 4) & 63);
    output += symbol((unit & 15) << 2);
  }
  return output;
}

function decode(text: string): string {
  if (text.length === 0) return '';
  if (text.length % 3 !== 0) throw new Error('长度不是 3 的倍数');
  let output = '';
  for (let index = 0; index < text.length; index += 3) {
    const high = text.charCodeAt(index) - ALPHABET_START;
    const middle = text.charCodeAt(index + 1) - ALPHABET_START;
    const low = text.charCodeAt(index + 2) - ALPHABET_START;
    if (
      high < 0 ||
      high >= ALPHABET_SIZE ||
      middle < 0 ||
      middle >= ALPHABET_SIZE ||
      low < 0 ||
      low >= ALPHABET_SIZE ||
      low % 4 !== 0
    ) {
      throw new Error('字符不在字表内');
    }
    output += String.fromCharCode((high << 10) | (middle << 4) | (low >> 2));
  }
  return output;
}

export const baseamasiroFeature: FeatureModule = {
  id: 'baseamasiro',
  async onMessage(ctx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/天城文加密 一段文字，或 /天城文解密 一段密文。');
      return;
    }

    const decoding = ctx.command?.name === '天城文解密';
    if (decoding ? text.length > MAX_DECODE : text.length > MAX_ENCODE) {
      reply('输入过长。加密最多 ' + MAX_ENCODE + ' 个字符，解密最多 ' + MAX_DECODE + ' 个字符。');
      return;
    }

    try {
      reply(
        (decoding ? '天城文解密：' : '天城文加密：') +
          (decoding ? decode(text) : encode(text)),
      );
    } catch {
      reply('这段密文不是有效的天城文编码，请检查是否被截断或混入了其他字符。');
    }
  },
};

export default baseamasiroFeature;
