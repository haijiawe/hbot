// base64gua：用 Unicode 六十四卦符号作为 64 个码位，做可逆文本编码。
//
// 每个 UTF-16 码元拆成 6+6+4 位，写成 3 个卦符；解密去掉末尾 2 个填充位。
// 这是 HBot 自有的 16 位分组格式，不与 ZeroBot 的 base64卦/TEA 互通。
import { reply, type FeatureModule } from 'hbot';

const ALPHABET_START = 0x4dc0;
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
      throw new Error('卦符不在字表内');
    }
    output += String.fromCharCode((high << 10) | (middle << 4) | (low >> 2));
  }
  return output;
}

export const base64guaFeature: FeatureModule = {
  id: 'base64gua',
  async onMessage(ctx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/六十四卦加密 一段文字，或 /六十四卦解密 一段密文。');
      return;
    }

    const decoding = ctx.command?.name === '六十四卦解密';
    if (decoding ? text.length > MAX_DECODE : text.length > MAX_ENCODE) {
      reply('输入过长。加密最多 ' + MAX_ENCODE + ' 个字符，解密最多 ' + MAX_DECODE + ' 个字符。');
      return;
    }

    try {
      reply(
        (decoding ? '六十四卦解密：' : '六十四卦加密：') +
          (decoding ? decode(text) : encode(text)),
      );
    } catch {
      reply('这段密文不是有效的六十四卦编码，请检查是否被截断或混入了其他字符。');
    }
  },
};

export default base64guaFeature;
