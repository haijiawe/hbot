// 今日运势：同一发送者在同一天得到同一结果，换天就换结果。
//
// 原 ZeroBot `wtf` 依赖群成员昵称和 @；当前入站上下文没有昵称字段，所以只按
// `senderId + 日期` 做确定性抽取，不猜昵称、不读群成员列表。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const FORTUNES = [
  '大吉：今天适合把拖了很久的事收尾。',
  '中吉：会有人主动找你，先听完再回答。',
  '小吉：慢一点反而更快，别抢最后一秒。',
  '平：按计划走，不要临时加戏。',
  '小凶：容易看漏细节，发消息前再读一遍。',
  '凶：少做重大决定，多喝热水。',
];

const GOOD = ['写代码', '整理桌面', '早睡', '复盘', '请人喝奶茶', '散步'];
const BAD = ['熬夜', '冲动消费', '和人抬杠', '临时改需求', '翻旧账', '空腹喝咖啡'];

const DAY_OFFSET_MS = 8 * 60 * 60 * 1000;

function hash(text: string): number {
  let value = 2166136261;
  for (let index = 0; index < text.length; index += 1) {
    value ^= text.charCodeAt(index);
    value = Math.imul(value, 16777619);
  }
  return value >>> 0;
}

function pick<T>(items: T[], seed: number, offset: number): T {
  return items[(seed + offset) % items.length] as T;
}

export const wtfFeature: FeatureModule = {
  id: 'wtf',
  async onMessage(ctx: MessageCtx) {
    // isolate 的本地时区不保证是 UTC+8，按 receivedAt 显式偏移。
    const date = new Date(ctx.receivedAt + DAY_OFFSET_MS);
    const day =
      date.getUTCFullYear() +
      '-' +
      (date.getUTCMonth() + 1) +
      '-' +
      date.getUTCDate();
    const seed = hash(ctx.senderId + '|' + day);
    const fortune = pick(FORTUNES, seed, 0);
    const good = pick(GOOD, seed, 7);
    const bad = pick(BAD, seed, 13);
    reply(
      '今日运势（' + day + '）\n' +
        fortune +
        '\n宜：' + good +
        '｜忌：' + bad,
    );
  },
};

export default wtfFeature;
