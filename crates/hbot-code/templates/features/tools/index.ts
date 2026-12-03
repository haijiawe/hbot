// 小工具：待办清单与二维码链接。
//
// 待办按「会话 + 发送者」隔离，最多 20 条；不建跨会话待办，也不做提醒调度。
// 二维码只返回公开 API 的图片链接，不上传内容到项目之外的服务。
import { reply, type FeatureModule } from 'hbot';

const MAX_TODOS = 20;
const MAX_TEXT = 120;

interface Todo {
  text: string;
  at: number;
}

function todosOf(value: unknown): Todo[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Todo => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Todo>;
    return typeof item.text === 'string' && typeof item.at === 'number';
  });
}

export const toolsFeature: FeatureModule = {
  id: 'tools',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = 'todo:' + ctx.conversationId + ':' + ctx.senderId;

    if (name === '二维码') {
      const text = args.slice(0, 400);
      if (text.length === 0) {
        reply('用法：/二维码 <文本或链接>。');
        return;
      }
      reply(
        '二维码（公开图片 API，点开即可保存）：\nhttps://api.qrserver.com/v1/create-qr-code/?size=320x320&data=' +
          encodeURIComponent(text),
      );
      return;
    }

    if (name === '完成') {
      const index = Number(args);
      const rows = todosOf(await ctx.kv.get(key));
      if (!Number.isInteger(index) || index < 1 || index > rows.length) {
        reply('用法：/完成 <序号>。先发 /待办 看序号。');
        return;
      }
      const [removed] = rows.splice(index - 1, 1);
      await ctx.kv.set(key, rows);
      reply('已完成：' + (removed?.text ?? '') + '。还剩 ' + rows.length + ' 条。');
      return;
    }

    if (name === '待办') {
      const rows = todosOf(await ctx.kv.get(key));
      if (args.length > 0) {
        if (rows.length >= MAX_TODOS) {
          reply('待办最多 ' + MAX_TODOS + ' 条，先完成几条再添加。');
          return;
        }
        rows.push({ text: args.slice(0, MAX_TEXT), at: ctx.receivedAt });
        await ctx.kv.set(key, rows);
        reply('已添加第 ' + rows.length + ' 条待办。发 /待办 查看。');
        return;
      }
      if (rows.length === 0) {
        reply('待办是空的。发 /待办 <内容> 添加一条。');
        return;
      }
      const lines = rows.map((row, index) => '  ' + (index + 1) + '. ' + row.text);
      reply('你的待办（' + rows.length + ' 条）：\n' + lines.join('\n') + '\n发 /完成 <序号> 勾掉。');
    }
  },
};

export default toolsFeature;
