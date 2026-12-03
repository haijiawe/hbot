// 基础功能：所有 Bot 的最小自检面。
//
// 它刻意不依赖 kv / history / ai / http：
// 新项目生成后，不配模型、不接平台、不开状态，也能验证
// 宿主 → 运行时 → 回复 这条链路是通的。
import { reply, type FeatureModule } from 'hbot';

const MAX_ID_CHARS = 128;
const MAX_PING_MS = 60_000;

function clip(value: string): string {
  return value.length > MAX_ID_CHARS ? value.slice(0, MAX_ID_CHARS) + '…' : value;
}

function kindName(kind: 'private' | 'group' | 'channel'): string {
  if (kind === 'private') return '私聊';
  if (kind === 'group') return '群聊';
  return '频道';
}

export const basicFeature: FeatureModule = {
  id: 'basic',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';

    if (name === 'ping') {
      const elapsed =
        Number.isFinite(ctx.receivedAt) && ctx.receivedAt > 0 ? Date.now() - ctx.receivedAt : -1;
      // 测试夹具的 receivedAt 是固定时间，差值可能很大；只在合理窗口内展示毫秒数。
      const suffix = elapsed >= 0 && elapsed <= MAX_PING_MS ? ' · ' + elapsed + 'ms' : '';
      reply('pong' + suffix);
      return;
    }

    if (name === '关于') {
      reply(
        [
          '基础 Bot 运行正常。',
          'botId：' + clip(ctx.botId),
          '会话：' + kindName(ctx.kind),
          '基础命令：/ping  /关于  /我的ID',
        ].join('\n'),
      );
      return;
    }

    if (name === '我的ID') {
      if (ctx.kind !== 'private') {
        reply('为避免在群里暴露平台 ID，请私聊发送 /我的ID。');
        return;
      }
      reply('senderId：' + clip(ctx.senderId) + '\nconversationId：' + clip(ctx.conversationId));
    }
  },
};

export default basicFeature;
