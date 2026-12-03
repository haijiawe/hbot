// 奇怪语言加解密：可逆的文本变换，不是安全加密。
//
// 英文字母做 ROT13；CJK 基本区汉字做 +13 的循环偏移；其他字符原样保留。
// 加密和解密共用同一张变换表，解密就是反向偏移。不要拿它保护秘密。
import { reply, type FeatureModule } from 'hbot';

const MAX_CHARS = 200;
const CJK_START = 0x4e00;
const CJK_END = 0x9fff;
const SHIFT = 13;

function rotate(code: number, delta: number): number {
  if (code >= 65 && code <= 90) {
    return 65 + ((code - 65 + delta + 26) % 26);
  }
  if (code >= 97 && code <= 122) {
    return 97 + ((code - 97 + delta + 26) % 26);
  }
  if (code >= CJK_START && code <= CJK_END) {
    const span = CJK_END - CJK_START + 1;
    return CJK_START + ((code - CJK_START + delta + span) % span);
  }
  return code;
}

function transform(text: string, delta: number): string {
  let output = '';
  for (const char of text) {
    const code = char.codePointAt(0);
    if (code === undefined) continue;
    output += String.fromCodePoint(rotate(code, delta));
  }
  return output;
}

export const crypterFeature: FeatureModule = {
  id: 'crypter',
  async onMessage(ctx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/加密 一段文字，或 /解密 一段文字。');
      return;
    }
    if (Array.from(text).length > MAX_CHARS) {
      reply('最多处理 ' + MAX_CHARS + ' 个字符。');
      return;
    }

    const decoding = ctx.command?.name === '解密';
    reply((decoding ? '解密：' : '加密：') + transform(text, decoding ? -SHIFT : SHIFT));
  },
};

export default crypterFeature;
