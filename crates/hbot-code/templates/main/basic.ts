// 所有模板共用的最小基础命令：/ping、/关于、/我的ID。
//
// 它不依赖 kv / history / ai / http，也不要求项目有功能包：
// 新项目生成后，不配模型、不接平台、不开状态，也能验证
// 宿主 → 运行时 → 回复 这条链路是通的。
import { reply, type MessageCtx } from 'hbot';

const MAX_ID_CHARS = 128;
const MAX_PING_MS = 60_000;
const MAX_FEATURES = 12;

function clip(value: string): string {
  return value.length > MAX_ID_CHARS ? value.slice(0, MAX_ID_CHARS) + '…' : value;
}

function commandOf(ctx: MessageCtx): string {
  if (ctx.command) return ctx.command.name;
  const text = (ctx.text ?? '').replace(/^@[^\s]+\s+/, '').trim();
  return text.startsWith('/') ? text.slice(1).trim() : text;
}

function kindName(kind: string | undefined): string {
  if (kind === 'private') return '私聊';
  if (kind === 'group') return '群聊';
  if (kind === 'channel') return '频道';
  return '未知';
}

function enabledCommands(ctx: MessageCtx): { features: number; commands: string[] } {
  const enabled = ctx.feature.list().filter((feature) => feature.enabled);
  const commands: string[] = [];
  for (const feature of enabled) {
    for (const command of feature.commands) {
      const normalized = '/' + command.replace(/^\//, '');
      if (!commands.includes(normalized)) commands.push(normalized);
    }
  }
  return { features: enabled.length, commands };
}

/** 命中基础命令时回复并返回 true；否则返回 false，让模板继续走自己的逻辑。 */
export async function handleBasic(ctx: MessageCtx): Promise<boolean> {
  const command = commandOf(ctx);

  if (command === 'ping' || command.toLowerCase() === 'ping') {
    const elapsed =
      Number.isFinite(ctx.receivedAt) && ctx.receivedAt > 0 ? Date.now() - ctx.receivedAt : -1;
    // 测试夹具的 receivedAt 是固定时间，差值可能很大；只在合理窗口内展示毫秒数。
    const suffix = elapsed >= 0 && elapsed <= MAX_PING_MS ? ' · ' + elapsed + 'ms' : '';
    reply('pong' + suffix);
    return true;
  }

  if (command === '关于') {
    const lines = [
      '基础 Bot 运行正常。',
      'botId：' + clip(ctx.botId ?? ''),
      '会话：' + kindName(ctx.kind),
      '基础命令：/ping  /关于  /我的ID',
    ];
    const { features, commands } = enabledCommands(ctx);
    if (commands.length > 0) {
      const shown = commands.slice(0, MAX_FEATURES).join('  ');
      const more = commands.length > MAX_FEATURES ? ' …' : '';
      lines.push('本会话已启用 ' + features + ' 个功能，共 ' + commands.length + ' 条命令：');
      lines.push(shown + more);
    }
    reply(lines.join('\n'));
    return true;
  }

  if (command === '我的ID') {
    if (ctx.kind !== 'private') {
      reply('为避免在群里暴露平台 ID，请私聊发送 /我的ID。');
      return true;
    }
    reply('senderId：' + clip(ctx.senderId ?? '') + '\nconversationId：' + clip(ctx.conversationId ?? ''));
    return true;
  }

  return false;
}
