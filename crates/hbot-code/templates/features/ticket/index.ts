// 工单管理：列表、详情、认领、关闭与我的工单。
//
// 工单由 `support` 在 `/反馈`、`/转人工` 时写入 `tickets:<conversationId>`；
// 这里只做会话内工单台账，不假装同步到外部工单系统。客服名单来自功能配置
// `ticket.agents`；为空时只有工单发起人能查看和关闭自己的工单。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 7 * 24 * 60 * 60 * 1000;
const MAX_TICKETS = 100;
const MAX_NOTE_CHARS = 200;

type TicketStatus = 'open' | 'claimed' | 'closed';

interface Ticket {
  id: string;
  reason: string;
  sender: string;
  status: TicketStatus;
  at: number;
  owner?: string;
  closedAt?: number;
  note?: string;
}

function agentsOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).agents;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function ticketsOf(value: unknown): Ticket[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Ticket => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Ticket>;
    return (
      typeof item.id === 'string' &&
      typeof item.reason === 'string' &&
      typeof item.sender === 'string' &&
      (item.status === 'open' || item.status === 'claimed' || item.status === 'closed') &&
      typeof item.at === 'number'
    );
  });
}

function objectOf(value: unknown): Record<string, unknown> | null {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return null;
  return value as Record<string, unknown>;
}

function isAgent(senderId: string, agents: string[]): boolean {
  return agents.includes(senderId);
}

function findTicket(tickets: Ticket[], id: string): Ticket | undefined {
  return tickets.find((ticket) => ticket.id === id);
}

export const ticketFeature: FeatureModule = {
  id: 'ticket',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const key = 'tickets:' + ctx.conversationId;
    const ticketKey = 'ticket:' + ctx.conversationId;
    const handoffKey = 'handoff:' + ctx.conversationId;
    const tickets = ticketsOf(await ctx.kv.get(key));
    const agents = agentsOf(ctx.feature.config('ticket'));
    const args = (ctx.command?.args ?? '').trim();
    const agent = isAgent(ctx.senderId, agents);

    if (name === '工单列表') {
      const open = tickets.filter((ticket) => ticket.status !== 'closed');
      if (open.length === 0) {
        reply('当前没有未关闭工单。');
        return;
      }
      const lines = open
        .slice(-10)
        .reverse()
        .map(
          (ticket) =>
            '  ' +
            ticket.id +
            ' [' +
            (ticket.status === 'claimed' ? '处理中' : '待认领') +
            '] ' +
            ticket.reason.slice(0, 60),
        );
      reply('未关闭工单 ' + open.length + ' 条：\n' + lines.join('\n') + '\n发 /工单 <ID> 看详情。');
      return;
    }

    if (name === '我的工单') {
      const mine = tickets.filter((ticket) => ticket.sender === ctx.senderId);
      if (mine.length === 0) {
        reply('你还没有提交过工单。发 /反馈 <问题> 可以建一条。');
        return;
      }
      const lines = mine
        .slice(-10)
        .reverse()
        .map(
          (ticket) =>
            '  ' +
            ticket.id +
            ' [' +
            (ticket.status === 'closed' ? '已关闭' : ticket.status === 'claimed' ? '处理中' : '待认领') +
            '] ' +
            ticket.reason.slice(0, 60),
        );
      reply('你的工单：\n' + lines.join('\n'));
      return;
    }

    if (name === '工单') {
      if (args.length === 0) {
        reply('用法：/工单 <ID>。');
        return;
      }
      const ticket = findTicket(tickets, args.split(/\s+/)[0] ?? '');
      if (ticket === undefined) {
        reply('没有找到这个工单。');
        return;
      }
      if (!agent && ticket.sender !== ctx.senderId) {
        reply('这个工单不属于你；请让客服或工单发起人查看。');
        return;
      }
      const owner = ticket.owner === undefined ? '未认领' : ticket.owner;
      reply(
        '工单 ' +
          ticket.id +
          '\n状态：' +
          (ticket.status === 'closed' ? '已关闭' : ticket.status === 'claimed' ? '处理中' : '待认领') +
          '\n发起人：' +
          ticket.sender +
          '\n处理人：' +
          owner +
          '\n原因：' +
          ticket.reason +
          (ticket.note ? '\n备注：' + ticket.note : ''),
      );
      return;
    }

    if (name === '认领工单') {
      if (!agent) {
        reply('只有配置在 ticket.agents 里的客服可以认领工单。');
        return;
      }
      const ticket = findTicket(tickets, args.split(/\s+/)[0] ?? '');
      if (ticket === undefined) {
        reply('没有找到这个工单。');
        return;
      }
      if (ticket.status === 'closed') {
        reply('这个工单已经关闭。');
        return;
      }
      ticket.status = 'claimed';
      ticket.owner = ctx.senderId;
      await ctx.kv.set(key, tickets.slice(-MAX_TICKETS), { ttlMs: TTL_MS });
      // 面板读的是 `ticket:` 主记录；只改台账会让运营一直看到“待接入”。
      const current = objectOf(await ctx.kv.get(ticketKey));
      if (current !== null && current.id === ticket.id) {
        await ctx.kv.set(
          ticketKey,
          { ...current, status: 'claimed', owner: ctx.senderId },
          { ttlMs: TTL_MS },
        );
      }
      reply('已认领工单 ' + ticket.id + '。处理完发 /关闭工单 ' + ticket.id + '。');
      return;
    }

    if (name === '关闭工单') {
      const parts = args.split(/\s+/).filter((part) => part.length > 0);
      const id = parts[0] ?? '';
      const ticket = findTicket(tickets, id);
      if (ticket === undefined) {
        reply('用法：/关闭工单 <ID> [备注]。');
        return;
      }
      if (!agent && ticket.sender !== ctx.senderId) {
        reply('只有客服或工单发起人可以关闭这个工单。');
        return;
      }
      if (ticket.status === 'closed') {
        reply('这个工单已经关闭。');
        return;
      }
      ticket.status = 'closed';
      ticket.closedAt = ctx.receivedAt;
      ticket.note = parts.slice(1).join(' ').slice(0, MAX_NOTE_CHARS) || ticket.note;
      await ctx.kv.set(key, tickets.slice(-MAX_TICKETS), { ttlMs: TTL_MS });
      // 关闭当前工单时同步主记录并撤掉人工接管；否则面板永远“待接入”、Bot 永远沉默。
      const current = objectOf(await ctx.kv.get(ticketKey));
      if (current !== null && current.id === ticket.id) {
        await ctx.kv.set(
          ticketKey,
          {
            ...current,
            status: 'closed',
            closedAt: ticket.closedAt,
            ...(ticket.note === undefined ? {} : { note: ticket.note }),
          },
          { ttlMs: TTL_MS },
        );
        await ctx.kv.delete(handoffKey);
      }
      reply('工单 ' + ticket.id + ' 已关闭。');
    }
  },
};

export default ticketFeature;
