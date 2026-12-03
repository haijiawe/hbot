// AI 陪伴：人设、心情、好感度与可选的全消息回复。
//
// `replyAll` 默认关闭；用 `/设定 开启` 打开后，本会话的普通消息才会交给模型。
// 好感度只是本地互动计数，不兑换权益，也不用来制造依赖或催促用户。
import { reply, type FeatureModule } from 'hbot';

const MAX_AFFECTION = 100;
const HISTORY_LIMIT = 8;
const DAILY_LINES = [
  '今天也辛苦了。先喝口水，再继续。',
  '如果今天没什么进展，也算好好过了一天。',
  '记得抬头看看窗外；屏幕之外也有天气。',
  '有话就说，没话也可以安静待一会儿。',
  '不用每次都表现得很有精神，累了就说累。',
];

function numberOrZero(value: unknown): number {
  const number = Number(value ?? 0);
  return Number.isFinite(number) ? number : 0;
}

function textOf(value: unknown): string {
  return typeof value === 'string' && value.trim().length > 0 ? value.trim() : '';
}

function memoriesOf(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value
    .filter((row): row is { text: string } => {
      if (row === null || typeof row !== 'object') return false;
      const item = row as { text?: unknown };
      return typeof item.text === 'string' && item.text.trim().length > 0;
    })
    .map((row) => row.text.trim())
    .slice(-10);
}

export const companionFeature: FeatureModule = {
  id: 'companion',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const modeKey = 'companion:mode:' + ctx.conversationId;
    const moodKey = 'companion:mood:' + ctx.conversationId + ':' + ctx.senderId;
    const affectionKey = 'companion:affection:' + ctx.conversationId + ':' + ctx.senderId;

    if (name === '设定') {
      const choice = (ctx.command?.args ?? '').trim();
      if (choice === '开启' || choice === '打开') {
        await ctx.kv.set(modeKey, true);
        reply('已开启本会话的陪伴回复。发 /设定 关闭 可以停。');
        return;
      }
      if (choice === '关闭' || choice === '停止') {
        await ctx.kv.set(modeKey, false);
        reply('已关闭陪伴回复；命令仍然可用。');
        return;
      }
      const enabled = Boolean(await ctx.kv.get(modeKey));
      reply('陪伴回复当前：' + (enabled ? '开启' : '关闭') + '。用法：/设定 开启 或 /设定 关闭。');
      return;
    }

    if (name === '心情') {
      const input = (ctx.command?.args ?? '').trim();
      if (input.length > 0) {
        await ctx.kv.set(moodKey, input.slice(0, 40));
        reply('记下了：今天的心情是「' + input.slice(0, 40) + '」。');
        return;
      }
      const mood = textOf(await ctx.kv.get(moodKey));
      reply(mood.length > 0 ? '你上次说的心情是「' + mood + '」。' : '还没记录心情。发 /心情 <一句话>。');
      return;
    }

    if (name === '好感') {
      const value = Math.min(MAX_AFFECTION, numberOrZero(await ctx.kv.get(affectionKey)));
      reply('当前好感度：' + value + ' / ' + MAX_AFFECTION + '。这是本地互动计数，不兑换任何权益。');
      return;
    }

    if (name === '日常') {
      const index = Math.floor(ctx.receivedAt / (24 * 60 * 60 * 1000)) % DAILY_LINES.length;
      reply(DAILY_LINES[index] ?? DAILY_LINES[0]);
      return;
    }

    if (ctx.command) return;
    if (!(await ctx.kv.get(modeKey))) return;

    const text = (ctx.text ?? '').trim();
    if (text.length === 0) return;

    const affection = Math.min(MAX_AFFECTION, numberOrZero(await ctx.kv.get(affectionKey)) + 1);
    await ctx.kv.set(affectionKey, affection);
    const mood = textOf(await ctx.kv.get(moodKey));
    const memories = memoriesOf(await ctx.kv.get('memory:' + ctx.conversationId + ':' + ctx.senderId));

    try {
      const history = await ctx.history(HISTORY_LIMIT);
      const context = history
        .filter((row) => row.text.trim().length > 0)
        .map((row) => (row.direction === 'inbound' ? '对方：' : '你：') + row.text.trim())
        .join('\n');
      const result = await ctx.ai.complete({
        system:
          '你是一个温和的 AI 陪伴者。记得最近聊过的事，回答简短、具体、不说教。' +
          '不假装是人类，不制造依赖，不索取隐私；遇到危险或医疗法律问题建议找真人专业帮助。' +
          (mood.length > 0 ? '对方今天的心情：' + mood + '。' : '') +
          (memories.length > 0 ? '对方明确让你记住的事：' + memories.join('；') + '。' : ''),
        prompt: (context.length > 0 ? '最近对话：\n' + context + '\n\n' : '') + '对方说：' + text,
        maxTokens: 512,
        temperature: 0.7,
      });
      const answer = result.text.trim();
      reply(answer.length > 0 ? answer : '我在。你可以慢慢说。');
    } catch (error) {
      ctx.log('陪伴 AI 回复失败：' + String(error));
      reply('我在，但这次模型没有接上。你可以再说一次，或先发 /心情 记一下。');
    }
  },
};

export default companionFeature;
