// 今日运势：纯计算，不读 KV、不碰网络。
//
// 同一天同一用户得到同一句，避免“反复抽到不同结果”把运势玩成刷屏；
// 日期按 UTC+8 切，和签到包保持同一个自然日。
import { reply, type FeatureModule } from 'hbot';

const DAY_OFFSET_MS = 8 * 60 * 60 * 1000;
const FORTUNES = [
  '适合把拖了很久的小事做掉，完成感会比想象中好。',
  '今天的信息量偏大，先记下来，晚上再决定要不要行动。',
  '会遇到一个愿意帮你的人，记得把需求说具体。',
  '适合整理桌面和待办，不适合临时加塞大任务。',
  '今天的好运在“少说一句”里，先听完再回复。',
  '有一笔小确幸，可能来自一顿饭或一句认可。',
  '适合推进需要专注的事，把消息提醒关一小时。',
  '今天不必证明自己，按自己的节奏走就很好。',
];

function dayKey(receivedAt: number): string {
  const shifted = new Date(receivedAt + DAY_OFFSET_MS);
  return (
    shifted.getUTCFullYear() + '-' + (shifted.getUTCMonth() + 1) + '-' + shifted.getUTCDate()
  );
}

function hash(text: string): number {
  let value = 2166136261;
  for (let index = 0; index < text.length; index += 1) {
    value ^= text.charCodeAt(index);
    value = Math.imul(value, 16777619);
  }
  return value >>> 0;
}

export const fortuneFeature: FeatureModule = {
  id: 'fortune',
  async onMessage(ctx) {
    const index = hash(dayKey(ctx.receivedAt) + ':' + ctx.senderId) % FORTUNES.length;
    reply('今日运势：' + FORTUNES[index]);
  },
};

export default fortuneFeature;
