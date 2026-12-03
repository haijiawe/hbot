// 群管动作：警告、禁言、解禁、踢人、撤回与管理记录。
//
// 和 `admin` 的区别：`admin` 只做欢迎语和只读概览；这里真的会调用
// `ctx.group.perform`。因此默认 `observeOnly: true`，只记录不执行；只有项目
// 在 `hbot.json` 声明 `group.mute` / `group.unmute` / `group.kick` /
// `group.recall`，并把 `moderation.observeOnly` 改成 false，动作才会发到平台。
//
// `managers` 为空时任何动作都不执行，避免脚手架默认把群管权限交给所有人。
import { reply, type FeatureModule } from 'hbot';

const LOG_LIMIT = 100;
const LOG_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const WARN_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_REASON_CHARS = 160;
const MAX_MUTE_MINUTES = 43_200;

interface ModConfig {
  observeOnly: boolean;
  managers: string[];
}

interface LogRow {
  at: number;
  action: string;
  target: string;
  by: string;
  detail: string;
}

function configOf(value: unknown): ModConfig {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) {
    return { observeOnly: true, managers: [] };
  }
  const raw = value as Record<string, unknown>;
  return {
    observeOnly: typeof raw.observeOnly === 'boolean' ? raw.observeOnly : true,
    managers: Array.isArray(raw.managers)
      ? raw.managers.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
      : [],
  };
}

function isManager(senderId: string, managers: string[]): boolean {
  return managers.includes(senderId);
}

function parseTarget(args: string): { target: string; rest: string } {
  const trimmed = args.trim();
  if (trimmed.length === 0) return { target: '', rest: '' };
  const split = trimmed.search(/\s/);
  const head = split < 0 ? trimmed : trimmed.slice(0, split);
  const rest = split < 0 ? '' : trimmed.slice(split).trim();
  const target = head.replace(/^@/, '').replace(/^<@!?/, '').replace(/>$/, '').trim();
  return { target, rest };
}

function reasonOf(text: string): string {
  return text.trim().slice(0, MAX_REASON_CHARS) || '未填写原因';
}

function logsOf(value: unknown): LogRow[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is LogRow => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<LogRow>;
    return (
      typeof item.at === 'number' &&
      typeof item.action === 'string' &&
      typeof item.target === 'string' &&
      typeof item.by === 'string' &&
      typeof item.detail === 'string'
    );
  });
}

export const moderationFeature: FeatureModule = {
  id: 'moderation',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const config = configOf(ctx.feature.config('moderation'));
    const logKey = 'moderation:log:' + ctx.conversationId;
    const args = (ctx.command?.args ?? '').trim();

    async function log(action: string, target: string, detail: string): Promise<void> {
      const rows = logsOf(await ctx.kv.get(logKey));
      rows.push({
        at: ctx.receivedAt,
        action,
        target: target || '—',
        by: ctx.senderId,
        detail: detail.slice(0, MAX_REASON_CHARS),
      });
      await ctx.kv.set(logKey, rows.slice(-LOG_LIMIT), { ttlMs: LOG_TTL_MS });
    }

    if (name === '管理记录') {
      const rows = logsOf(await ctx.kv.get(logKey));
      if (rows.length === 0) {
        reply('还没有管理动作记录。先配置 moderation.managers，再用 /警告、/禁言 等命令。');
        return;
      }
      const lines = rows
        .slice(-10)
        .reverse()
        .map(
          (row) =>
            '  ' +
            new Date(row.at).toISOString().slice(5, 16).replace('T', ' ') +
            ' ' +
            row.action +
            ' ' +
            row.target +
            '：' +
            row.detail,
        );
      reply('最近管理动作：\n' + lines.join('\n'));
      return;
    }

    if (!isManager(ctx.senderId, config.managers)) {
      reply('只有配置在 moderation.managers 里的管理员可以执行这个动作。');
      return;
    }

    if (name === '警告') {
      const parsed = parseTarget(args);
      if (parsed.target.length === 0) {
        reply('用法：/警告 <用户ID> <原因>。');
        return;
      }
      const reason = reasonOf(parsed.rest);
      const warnKey = 'moderation:warn:' + ctx.conversationId + ':' + parsed.target;
      const count = Number((await ctx.kv.get(warnKey)) ?? 0) + 1;
      await ctx.kv.set(warnKey, count, { ttlMs: WARN_TTL_MS });
      await log('警告', parsed.target, reason + '（累计 ' + count + ' 次）');
      reply('已记录警告：' + parsed.target + '（第 ' + count + ' 次）。原因：' + reason);
      return;
    }

    if (name === '禁言' || name === '解禁' || name === '踢人') {
      const parsed = parseTarget(args);
      if (parsed.target.length === 0) {
        reply('用法：/' + name + ' <用户ID>' + (name === '禁言' ? ' <分钟> [原因]' : ' [原因]') + '。');
        return;
      }

      if (name === '禁言') {
        const parts = parsed.rest.split(/\s+/).filter((part) => part.length > 0);
        const minutes = Number(parts[0] ?? '');
        if (!Number.isFinite(minutes) || minutes <= 0) {
          reply('用法：/禁言 <用户ID> <分钟> [原因]。');
          return;
        }
        const seconds = Math.max(60, Math.min(MAX_MUTE_MINUTES * 60, Math.floor(minutes) * 60));
        const reason = reasonOf(parts.slice(1).join(' '));
        if (config.observeOnly) {
          await log('禁言（观察）', parsed.target, reason + '，' + Math.floor(seconds / 60) + ' 分钟');
          reply('当前是观察模式，没有执行禁言；只记录了意图。把 moderation.observeOnly 改成 false 后才会调用群管。');
          return;
        }
        try {
          await ctx.group.perform('mute', {
            conversationId: ctx.conversationExternalId,
            user: parsed.target,
            durationSeconds: seconds,
          });
          await log('禁言', parsed.target, reason + '，' + Math.floor(seconds / 60) + ' 分钟');
          reply('已禁言 ' + parsed.target + '，' + Math.floor(seconds / 60) + ' 分钟。');
        } catch (error) {
          ctx.log('禁言失败：' + String(error));
          reply('禁言没有执行成功：' + String(error));
        }
        return;
      }

      const reason = reasonOf(parsed.rest);
      if (config.observeOnly) {
        await log(name + '（观察）', parsed.target, reason);
        reply('当前是观察模式，没有执行' + name + '；只记录了意图。');
        return;
      }
      try {
        await ctx.group.perform(name === '解禁' ? 'unmute' : 'kick', {
          conversationId: ctx.conversationExternalId,
          user: parsed.target,
        });
        await log(name, parsed.target, reason);
        reply('已执行' + name + '：' + parsed.target + '。');
      } catch (error) {
        ctx.log(name + '失败：' + String(error));
        reply(name + '没有执行成功：' + String(error));
      }
      return;
    }

    if (name === '撤回') {
      const messageId = args.length > 0 ? args.split(/\s+/)[0] ?? '' : ctx.externalId;
      if (messageId.length === 0) {
        reply('用法：/撤回 <平台消息ID>；不带参数时撤回当前命令消息。');
        return;
      }
      if (config.observeOnly) {
        await log('撤回（观察）', messageId, '未执行');
        reply('当前是观察模式，没有执行撤回；只记录了意图。');
        return;
      }
      try {
        await ctx.group.perform('recall', {
          conversationId: ctx.conversationExternalId,
          messageId,
        });
        await log('撤回', messageId, '已撤回');
        reply('已请求撤回消息：' + messageId + '。');
      } catch (error) {
        ctx.log('撤回失败：' + String(error));
        reply('撤回没有执行成功：' + String(error));
      }
    }
  },
};

export default moderationFeature;
