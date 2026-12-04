// 社群管理：欢迎语、验证说明、管理日志与活跃概览。
//
// 这里刻意不自动踢人/不自动批准入群申请：群事件（OneBot 入群/退群/申请/戳一戳/
// 撤回）已经统一成 `eventType != 'message'` 的入站事件，但破坏性动作和“代表管理员
// 批准”都不该在脚手架里默认打开。欢迎语与验证说明只读本会话 KV，和 `/设置欢迎`
// 是同一份数据；需要群管动作时，在 preset 声明的 `group.*` 能力下另写显式命令，
// 并先跑目标平台的适配器冒烟。
import { reply, type FeatureModule } from 'hbot';

const LOG_LIMIT = 20;
const HISTORY_LIMIT = 50;
const LOG_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const DEFAULT_WELCOME = '欢迎加入，先看 /规则；有问题发 /反馈。';

interface LogRow {
  at: number;
  text: string;
}

function textOf(config: unknown, key: string, fallback: string): string {
  if (config === null || typeof config !== 'object') return fallback;
  const raw = (config as Record<string, unknown>)[key];
  return typeof raw === 'string' && raw.trim().length > 0 ? raw.trim() : fallback;
}

function rowsOf(value: unknown): LogRow[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is LogRow => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<LogRow>;
    return typeof item.at === 'number' && typeof item.text === 'string';
  });
}

export const adminFeature: FeatureModule = {
  id: 'admin',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const config = ctx.feature.config('admin');
    const welcomeKey = 'admin:welcome:' + ctx.conversationId;
    const logKey = 'admin:log:' + ctx.conversationId;

    async function log(text: string): Promise<void> {
      const rows = rowsOf(await ctx.kv.get(logKey));
      rows.push({ at: ctx.receivedAt, text: text.slice(0, 160) });
      await ctx.kv.set(logKey, rows.slice(-LOG_LIMIT), { ttlMs: LOG_TTL_MS });
    }

    // 群事件复用 onMessage 进来：没有命令文本，按 `eventType` 分支。
    // 欢迎语 / 验证说明都从本会话的 KV 读，和 `/设置欢迎` 是同一份数据。
    // `?? 'message'`：旧事件 / 测试夹具可能没有这个字段，按普通消息处理。
    const eventType = ctx.eventType ?? 'message';
    if (eventType !== 'message') {
      const actor = ctx.actorId || ctx.senderId;
      if (eventType === 'member_joined') {
        const saved = await ctx.kv.get(welcomeKey);
        const welcome = typeof saved === 'string' && saved.length > 0 ? saved : DEFAULT_WELCOME;
        reply(welcome.split('{user}').join(actor).split('{name}').join(actor));
        await log('欢迎新成员 ' + actor);
        return;
      }
      if (eventType === 'join_request') {
        const verify = textOf(config, 'verifyText', '入群验证由平台侧或管理员处理；本 Bot 先记录，不自动踢人。');
        reply(verify);
        await log('入群申请：' + actor + (ctx.text ? '（' + ctx.text.slice(0, 80) + '）' : ''));
        return;
      }
      if (eventType === 'message_recalled') {
        await log('消息被撤回：' + (ctx.targetId ?? '未知消息') + '，发送者 ' + actor);
        return;
      }
      if (eventType === 'member_left') {
        await log('成员退群：' + actor);
        return;
      }
      if (eventType === 'poked') {
        await log('戳一戳：' + actor + ' → ' + (ctx.targetId ?? '未知目标'));
        return;
      }
      // 其它群事件只记录，不自动回应，避免两个 Bot 互相刷屏。
      return;
    }

    if (name === '设置欢迎') {
      const next = (ctx.command?.args ?? '').trim().slice(0, 200);
      if (next.length === 0) {
        const saved = await ctx.kv.get(welcomeKey);
        const current = typeof saved === 'string' && saved.length > 0 ? saved : DEFAULT_WELCOME;
        reply('用法：/设置欢迎 <欢迎语>。当前：' + current);
        return;
      }
      await ctx.kv.set(welcomeKey, next);
      await log('设置欢迎语');
      reply('欢迎语已更新。发送 /欢迎 可查看。');
      return;
    }

    if (name === '欢迎') {
      const saved = await ctx.kv.get(welcomeKey);
      const welcome = typeof saved === 'string' && saved.length > 0 ? saved : DEFAULT_WELCOME;
      reply(welcome);
      return;
    }

    if (name === '验证') {
      reply(textOf(config, 'verifyText', '入群验证由平台侧或管理员处理；本 Bot 先记录，不自动踢人。'));
      return;
    }

    if (name === '管理日志') {
      const rows = rowsOf(await ctx.kv.get(logKey));
      if (rows.length === 0) {
        reply('还没有管理操作记录。先用 /设置欢迎 写一条欢迎语。');
        return;
      }
      const lines = rows
        .slice(-10)
        .reverse()
        .map((row) => '  ' + new Date(row.at).toISOString().slice(5, 16).replace('T', ' ') + ' ' + row.text);
      reply('最近管理操作：\n' + lines.join('\n'));
      return;
    }

    if (name === '活跃') {
      const history = await ctx.history(HISTORY_LIMIT);
      const inbound = history.filter((row) => row.direction === 'inbound' && row.senderId !== '');
      const users = new Set(inbound.map((row) => row.senderId));
      const times = inbound.map((row) => row.at).filter((at) => Number.isFinite(at));
      const span = times.length >= 2 ? Math.max(...times) - Math.min(...times) : 0;
      const minutes = Math.max(0, Math.floor(span / 60000));
      reply(
        '最近 ' +
          HISTORY_LIMIT +
          ' 条消息：' +
          inbound.length +
          ' 条用户发言，' +
          users.size +
          ' 位用户，跨度 ' +
          (minutes < 1 ? '不到 1 分钟' : minutes + ' 分钟') +
          '。',
      );
    }
  },
};

export default adminFeature;
