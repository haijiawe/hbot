// 开发小工具：哈希、时间戳、UUID、JSON 格式化与四则运算。
//
// 全部在本地完成，不读外部服务，也不保存状态。`哈希` 是 FNV-1a 32 位，
// 只适合校验/索引，不是密码学哈希；`uuid` 用 Math.random 生成 v4 形状，
// 不用于安全令牌。
import { reply, type FeatureModule } from 'hbot';

function fnv1a(text: string): string {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(16).padStart(8, '0');
}

function uuidV4(): string {
  return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (char) => {
    const random = Math.floor(Math.random() * 16);
    const value = char === 'x' ? random : (random & 0x3) | 0x8;
    return value.toString(16);
  });
}

function formatDate(ms: number): string {
  if (!Number.isFinite(ms)) return '无效时间';
  return new Date(ms).toISOString().replace('T', ' ').replace('.000Z', ' UTC');
}

export const devtoolsFeature: FeatureModule = {
  id: 'devtools',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();

    if (name === '哈希') {
      if (args.length === 0) {
        reply('用法：/哈希 <文本>。返回 FNV-1a 32 位十六进制，不是密码学哈希。');
        return;
      }
      reply('FNV-1a：' + fnv1a(args) + '\n长度：' + args.length + ' 字符。');
      return;
    }

    if (name === '时间戳') {
      if (args.length === 0) {
        const now = ctx.receivedAt;
        reply('当前时间：' + formatDate(now) + '\nUnix 秒：' + Math.floor(now / 1000) + '\nUnix 毫秒：' + now);
        return;
      }
      if (/^\d+$/.test(args)) {
        const raw = Number(args);
        const ms = args.length >= 13 ? raw : raw * 1000;
        reply('输入：' + args + '\n' + formatDate(ms) + '\nUnix 毫秒：' + ms);
        return;
      }
      const ms = Date.parse(args);
      if (!Number.isFinite(ms)) {
        reply('无法解析这个时间。用法：/时间戳 1700000000 或 /时间戳 2026-12-03 10:00:00。');
        return;
      }
      reply('输入：' + args + '\nUnix 秒：' + Math.floor(ms / 1000) + '\nUnix 毫秒：' + ms);
      return;
    }

    if (name === 'uuid') {
      reply(uuidV4());
      return;
    }

    if (name === 'json') {
      if (args.length === 0) {
        reply('用法：/json {"a":1}。');
        return;
      }
      try {
        const formatted = JSON.stringify(JSON.parse(args), null, 2);
        reply(formatted.length > 3000 ? formatted.slice(0, 3000) + '\n…（已截断）' : formatted);
      } catch (error) {
        reply('JSON 解析失败：' + String(error));
      }
      return;
    }

    if (name === '计算') {
      const parts = args.split(/\s+/).filter((part) => part.length > 0);
      if (parts.length !== 3) {
        reply('用法：/计算 <数字> <+ - * / %> <数字>。');
        return;
      }
      const left = Number(parts[0]);
      const right = Number(parts[2]);
      const operator = parts[1];
      if (!Number.isFinite(left) || !Number.isFinite(right)) {
        reply('两个操作数都必须是数字。');
        return;
      }
      let result: number;
      switch (operator) {
        case '+':
          result = left + right;
          break;
        case '-':
          result = left - right;
          break;
        case '*':
          result = left * right;
          break;
        case '/':
          if (right === 0) {
            reply('除数不能为 0。');
            return;
          }
          result = left / right;
          break;
        case '%':
          if (right === 0) {
            reply('取模的除数不能为 0。');
            return;
          }
          result = left % right;
          break;
        default:
          reply('只支持 + - * / %。');
          return;
      }
      reply(left + ' ' + operator + ' ' + right + ' = ' + result);
    }
  },
};

export default devtoolsFeature;
