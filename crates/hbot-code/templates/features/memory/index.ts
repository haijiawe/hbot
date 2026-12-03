// 长期记忆：把用户明确说“记住”的事存进会话 KV，供 `/回忆` 和 `companion` 使用。
//
// 不自动从聊天里抽取事实：只有 `/记住` 才写入，避免把玩笑、隐私或模型猜测
// 当成长期记忆。每个会话 + 用户最多 50 条，30 天后过期。
import { reply, type FeatureModule } from 'hbot';

const MAX_MEMORIES = 50;
const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_TEXT_CHARS = 200;
const HISTORY_LIMIT = 8;

interface Memory {
  text: string;
  at: number;
}

function memoriesOf(value: unknown): Memory[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Memory => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Memory>;
    return typeof item.text === 'string' && item.text.trim().length > 0 && typeof item.at === 'number';
  });
}

export const memoryFeature: FeatureModule = {
  id: 'memory',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const key = 'memory:' + ctx.conversationId + ':' + ctx.senderId;
    const memories = memoriesOf(await ctx.kv.get(key));
    const args = (ctx.command?.args ?? '').trim();

    if (name === '记住') {
      const text = args.slice(0, MAX_TEXT_CHARS);
      if (text.length === 0) {
        reply('用法：/记住 <要记住的事>。只记你明确让我记的内容。');
        return;
      }
      const next = memories.filter((memory) => memory.text !== text);
      next.push({ text, at: ctx.receivedAt });
      await ctx.kv.set(key, next.slice(-MAX_MEMORIES), { ttlMs: TTL_MS });
      reply('记住了：' + text + '。发 /回忆 可以看，发 /忘记 <关键词> 可以删。');
      return;
    }

    if (name === '忘记') {
      if (args.length === 0) {
        reply('用法：/忘记 <关键词>。');
        return;
      }
      const next = memories.filter((memory) => !memory.text.includes(args));
      if (next.length === memories.length) {
        reply('没有找到包含「' + args + '」的记忆。');
        return;
      }
      await ctx.kv.set(key, next, { ttlMs: TTL_MS });
      reply('已删掉 ' + (memories.length - next.length) + ' 条相关记忆。');
      return;
    }

    if (name === '记忆') {
      if (memories.length === 0) {
        reply('还没有长期记忆。发 /记住 <内容> 建一条。');
        return;
      }
      reply('你让我记住的事：\n' + memories.map((memory) => '  · ' + memory.text).join('\n'));
      return;
    }

    if (name === '回忆') {
      if (args.length === 0) {
        reply(
          memories.length === 0
            ? '还没有长期记忆。发 /记住 <内容> 建一条。'
            : '我记得：\n' + memories.map((memory) => '  · ' + memory.text).join('\n'),
        );
        return;
      }
      if (memories.length === 0) {
        reply('我还没有关于你的长期记忆。可以先用 /记住 告诉我。');
        return;
      }
      try {
        const history = await ctx.history(HISTORY_LIMIT);
        const recent = history
          .filter((row) => row.text.trim().length > 0)
          .map((row) => (row.direction === 'inbound' ? '对方：' : '你：') + row.text.trim())
          .join('\n');
        const facts = memories.map((memory) => '- ' + memory.text).join('\n');
        const result = await ctx.ai.complete({
          system:
            '你是温和的陪伴者。只根据给定的长期记忆和最近对话回答；' +
            '不要编造没有记录的事实，不要把记忆内容说成是系统监控得到的。',
          prompt: '长期记忆：\n' + facts + '\n\n最近对话：\n' + recent + '\n\n对方问：' + args,
          maxTokens: 512,
          temperature: 0.5,
        });
        const answer = result.text.trim();
        reply(answer.length > 0 ? answer : '我记得这些：\n' + facts);
      } catch (error) {
        ctx.log('回忆 AI 失败：' + String(error));
        reply('模型这次没有接上。我先把记录给你：\n' + memories.map((memory) => '  · ' + memory.text).join('\n'));
      }
    }
  },
};

export default memoryFeature;
