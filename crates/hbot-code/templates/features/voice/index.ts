// 语音客服与回拨：语音菜单、语音工单、回拨队列、坐席认领和音频回复。
//
// 宿主只转发语音附件的元数据，不内置 ASR，也不替项目拨打电话。这里把“语音”
// 拆成可落地的两步：① 收到语音消息时明确告知转写边界，并允许建语音工单/回拨；
// ② 客服可以用 `ctx.sendAudio` 发送项目内音频或公开音频 URL（远程 URL 需要
// permissions.http）。工单写 `tickets:<conversationId>`，与 `ticket` 包共用台账。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const TICKET_TTL_MS = 7 * 24 * 60 * 60 * 1000;
const MAX_CALLBACKS = 200;
const MAX_TICKETS = 100;
const MAX_TEXT_CHARS = 300;
const DEFAULT_GREETING = '你好，这里是语音客服。请描述问题，或发 /回拨 预约人工回拨。';

type CallbackStatus = 'waiting' | 'claimed' | 'done';
type TicketStatus = 'open' | 'claimed' | 'closed';

interface CallbackRow {
  id: string;
  sender: string;
  reason: string;
  status: CallbackStatus;
  at: number;
  owner?: string;
  note?: string;
  doneAt?: number;
}

interface TicketRow {
  id: string;
  reason: string;
  sender: string;
  status: TicketStatus;
  at: number;
  owner?: string;
  closedAt?: number;
  note?: string;
}

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function agentsOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).agents;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function callbacksOf(value: unknown): CallbackRow[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is CallbackRow => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<CallbackRow>;
    return (
      typeof item.id === 'string' &&
      typeof item.sender === 'string' &&
      typeof item.reason === 'string' &&
      (item.status === 'waiting' || item.status === 'claimed' || item.status === 'done') &&
      typeof item.at === 'number'
    );
  });
}

function ticketsOf(value: unknown): TicketRow[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is TicketRow => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<TicketRow>;
    return (
      typeof item.id === 'string' &&
      typeof item.reason === 'string' &&
      typeof item.sender === 'string' &&
      (item.status === 'open' || item.status === 'claimed' || item.status === 'closed') &&
      typeof item.at === 'number'
    );
  });
}

function ticketId(now: number): string {
  return 'T' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 6).toUpperCase();
}

function callbackId(now: number): string {
  return 'V' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 6).toUpperCase();
}

function splitFields(args: string): string[] {
  return args.replace(/｜/g, '|').split('|').map((part) => part.trim());
}

function findCallback(callbacks: CallbackRow[], id: string): CallbackRow | undefined {
  const wanted = id.trim().toUpperCase();
  return callbacks.find((row) => row.id.toUpperCase() === wanted);
}

function maskUser(id: string): string {
  if (id.length <= 4) return '用户' + id;
  return id.slice(0, 2) + '***' + id.slice(-2);
}

function callbackStatusLabel(status: CallbackStatus): string {
  if (status === 'claimed') return '处理中';
  if (status === 'done') return '已完成';
  return '待回拨';
}

export const voiceFeature: FeatureModule = {
  id: 'voice',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const callbacksKey = 'voice:callbacks:' + ctx.conversationId;
    const greetingKey = 'voice:greeting:' + ctx.conversationId;
    const ticketsKey = 'tickets:' + ctx.conversationId;
    const ticketKey = 'ticket:' + ctx.conversationId;

    if (name === '') {
      const audio = (ctx.attachments ?? []).find((item) => item.kind === 'audio');
      if (audio !== undefined) {
        reply(
          '收到语音消息。当前宿主只转发附件元数据，没有接 ASR；请发文字描述问题，' +
            '或发 /语音工单 <问题> 建一条回拨工单。',
        );
      }
      return;
    }

    const managers = managersOf(ctx.feature.config('voice'));
    const agents = agentsOf(ctx.feature.config('ticket'));
    const staff = managers.includes(ctx.senderId) || agents.includes(ctx.senderId);
    const callbacks = callbacksOf(await ctx.kv.get(callbacksKey));
    const tickets = ticketsOf(await ctx.kv.get(ticketsKey));
    const greetingRaw = await ctx.kv.get(greetingKey);
    const greeting =
      typeof greetingRaw === 'string' && greetingRaw.trim().length > 0 ? greetingRaw.trim() : DEFAULT_GREETING;

    async function saveCallbacks(next: CallbackRow[]): Promise<void> {
      await ctx.kv.set(callbacksKey, next.slice(-MAX_CALLBACKS), { ttlMs: TTL_MS });
    }

    async function saveTickets(next: TicketRow[], current?: TicketRow): Promise<void> {
      await ctx.kv.set(ticketsKey, next.slice(-MAX_TICKETS), { ttlMs: TICKET_TTL_MS });
      if (current !== undefined) {
        await ctx.kv.set(ticketKey, current, { ttlMs: TICKET_TTL_MS });
      }
    }

    if (name === '语音菜单') {
      reply(
        greeting +
          '\n1. /语音工单 <问题>：建工单并进回拨队列\n' +
          '2. /回拨 [原因]：只约回拨\n' +
          '3. /语音状态：看当前配置和队列概况\n' +
          '4. /回拨队列（客服）：看待处理回拨',
      );
      return;
    }

    if (name === '语音工单') {
      const reason = args.slice(0, MAX_TEXT_CHARS);
      if (reason.length === 0) {
        reply('用法：/语音工单 <问题描述>。');
        return;
      }
      if (tickets.length >= MAX_TICKETS) {
        reply('工单已到 ' + MAX_TICKETS + ' 条上限，先让客服关闭旧工单。');
        return;
      }
      const ticket: TicketRow = {
        id: ticketId(ctx.receivedAt),
        reason,
        sender: ctx.senderId,
        status: 'open',
        at: ctx.receivedAt,
      };
      tickets.push(ticket);
      await saveTickets(tickets, ticket);
      if (callbacks.length >= MAX_CALLBACKS) {
        reply('已创建语音工单 ' + ticket.id + '，但回拨队列已满，客服会按工单顺序处理。');
        return;
      }
      const callback: CallbackRow = {
        id: callbackId(ctx.receivedAt),
        sender: ctx.senderId,
        reason,
        status: 'waiting',
        at: ctx.receivedAt,
      };
      callbacks.push(callback);
      await saveCallbacks(callbacks);
      reply('已创建语音工单 ' + ticket.id + '，并加入回拨队列 ' + callback.id + '。');
      return;
    }

    if (name === '回拨') {
      if (callbacks.length >= MAX_CALLBACKS) {
        reply('回拨队列已满，请稍后再试或直接发 /语音工单。');
        return;
      }
      const existing = callbacks.find(
        (row) => row.sender === ctx.senderId && (row.status === 'waiting' || row.status === 'claimed'),
      );
      if (existing !== undefined) {
        reply('你已经有一条待处理回拨 ' + existing.id + '，客服会按队列联系。');
        return;
      }
      const reason = (args.length > 0 ? args : '语音回拨').slice(0, MAX_TEXT_CHARS);
      const callback: CallbackRow = {
        id: callbackId(ctx.receivedAt),
        sender: ctx.senderId,
        reason,
        status: 'waiting',
        at: ctx.receivedAt,
      };
      callbacks.push(callback);
      await saveCallbacks(callbacks);
      reply('已加入回拨队列 ' + callback.id + '。客服认领后会联系你。');
      return;
    }

    if (name === '回拨队列') {
      if (!staff) {
        reply('只有配置在 voice.managers 或 ticket.agents 里的客服可以查看回拨队列。');
        return;
      }
      const open = callbacks.filter((row) => row.status !== 'done');
      if (open.length === 0) {
        reply('当前没有待处理回拨。');
        return;
      }
      const lines = open
        .slice(-20)
        .reverse()
        .map(
          (row) =>
            '  ' +
            row.id +
            ' [' +
            callbackStatusLabel(row.status) +
            '] ' +
            maskUser(row.sender) +
            '｜' +
            row.reason.slice(0, 60),
        );
      reply('待处理回拨 ' + open.length + ' 条：\n' + lines.join('\n'));
      return;
    }

    if (name === '认领回拨') {
      if (!staff) {
        reply('只有配置在 voice.managers 或 ticket.agents 里的客服可以认领回拨。');
        return;
      }
      const callback = findCallback(callbacks, args.split(/\s+/)[0] ?? '');
      if (callback === undefined) {
        reply('没有找到这个回拨 ID。');
        return;
      }
      if (callback.status === 'done') {
        reply('这条回拨已经完成。');
        return;
      }
      callback.status = 'claimed';
      callback.owner = ctx.senderId;
      await saveCallbacks(callbacks);
      reply('已认领回拨 ' + callback.id + '，完成发 /完成回拨 ' + callback.id + '|<备注>。');
      return;
    }

    if (name === '完成回拨') {
      const parts = splitFields(args);
      const callback = findCallback(callbacks, parts[0] ?? '');
      if (callback === undefined) {
        reply('没有找到这个回拨 ID。');
        return;
      }
      if (!staff && callback.owner !== ctx.senderId) {
        reply('只有客服或这条回拨的认领人可以完成回拨。');
        return;
      }
      if (callback.status === 'done') {
        reply('这条回拨已经完成。');
        return;
      }
      callback.status = 'done';
      callback.owner = callback.owner ?? ctx.senderId;
      callback.note = (parts[1] ?? '').slice(0, MAX_TEXT_CHARS);
      callback.doneAt = ctx.receivedAt;
      await saveCallbacks(callbacks);
      reply('已完成回拨 ' + callback.id + '。');
      return;
    }

    if (name === '语音话术') {
      if (!managers.includes(ctx.senderId)) {
        reply('只有配置在 voice.managers 里的语音客服管理员可以改话术。');
        return;
      }
      const text = args.slice(0, 500);
      if (text.length === 0) {
        reply('用法：/语音话术 <开场白>。');
        return;
      }
      await ctx.kv.set(greetingKey, text, { ttlMs: TTL_MS });
      reply('已更新语音开场白。');
      return;
    }

    if (name === '语音状态') {
      const waiting = callbacks.filter((row) => row.status === 'waiting').length;
      const claimed = callbacks.filter((row) => row.status === 'claimed').length;
      const done = callbacks.filter((row) => row.status === 'done').length;
      reply(
        '语音客服状态：\n' +
          '开场白：' +
          greeting +
          '\n回拨：待回拨 ' +
          waiting +
          '｜处理中 ' +
          claimed +
          '｜已完成 ' +
          done +
          '\nASR：未接入（收到的音频只转发附件元数据）\n' +
          '音频回复：支持项目内音频或公开音频 URL；远程 URL 需要 permissions.http\n' +
          '工单：' +
          tickets.length +
          ' 条（与 /工单列表 共用台账）',
      );
      return;
    }

    if (name === '语音回复') {
      if (!staff) {
        reply('只有配置在 voice.managers 或 ticket.agents 里的客服可以发送语音回复。');
        return;
      }
      if (args.length === 0) {
        reply('用法：/语音回复 <项目内音频相对路径 或 公开音频 URL>。');
        return;
      }
      try {
        await ctx.sendAudio(ctx.conversationId, args);
        reply('已发送语音回复：' + args + '。');
      } catch (error) {
        reply(
          '语音发送失败：' +
            String(error) +
            '。项目内路径请检查文件是否存在；远程 URL 需先在 hbot.json 的 permissions.http 里允许对应域名。',
        );
      }
      return;
    }

    if (name === '删除回拨') {
      if (!managers.includes(ctx.senderId)) {
        reply('只有配置在 voice.managers 里的语音客服管理员可以删除回拨。');
        return;
      }
      const id = args.split(/\s+/)[0] ?? '';
      const index = callbacks.findIndex((row) => row.id.toUpperCase() === id.toUpperCase());
      if (index < 0) {
        reply('没有找到这个回拨 ID。');
        return;
      }
      const [removed] = callbacks.splice(index, 1);
      await saveCallbacks(callbacks);
      reply('已删除回拨 ' + (removed?.id ?? id) + '。');
      return;
    }
  },
};

export default voiceFeature;
