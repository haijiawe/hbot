import type { MessageCtx } from 'hbot';
import { defineBot, reply } from 'hbot';
import { handleBasic } from './basic';
import {
  FLOW_TTL_MS,
  isValidContact,
  kindLabel,
  kindOf,
  normalizeContact,
  promptFor,
  summaryOf,
  type FlowState,
} from './flow';

const HOUR_MS = 60 * 60 * 1000;
const DAY_MS = 24 * HOUR_MS;
const REQUEST_TTL_MS = 30 * DAY_MS;
const TICKET_TTL_MS = 7 * DAY_MS;

const HELP = [
  '可用命令：',
  '/办理  开始新的办理',
  '/状态  查看当前进度或最近提交',
  '/确认  在确认步骤提交',
  '/撤销  撤回最近一次待处理提交',
  '/取消  放弃当前办理',
  '/帮助  查看这条说明',
].join('\n');

function commandOf(text: string): string {
  return text.replace(/^@[^\s]+\s+/, '').trim();
}

function flowKey(ctx: MessageCtx): string {
  return 'flow:' + ctx.conversationId + ':' + ctx.senderId;
}

function ticketKey(ctx: MessageCtx): string {
  return 'ticket:' + ctx.conversationId;
}

function lastKey(ctx: MessageCtx): string {
  return 'last-request:' + ctx.conversationId + ':' + ctx.senderId;
}

async function loadFlow(ctx: MessageCtx): Promise<FlowState | null> {
  const value = await ctx.kv.get(flowKey(ctx));
  return value && typeof value === 'object' ? (value as FlowState) : null;
}

async function saveFlow(ctx: MessageCtx, flow: FlowState): Promise<void> {
  flow.updatedAt = Date.now();
  await ctx.kv.set(flowKey(ctx), flow, { ttlMs: FLOW_TTL_MS });
}

function requestId(ctx: MessageCtx): string {
  const token = (ctx.messageId || String(Date.now()))
    .replace(/[^a-zA-Z0-9]/g, '')
    .slice(0, 12)
    .toUpperCase();
  return 'R' + (token || Date.now().toString(36).toUpperCase());
}

async function submitFlow(ctx: MessageCtx, flow: FlowState): Promise<void> {
  const now = Date.now();
  const id = requestId(ctx);
  const requestKey = 'request:' + id;
  if (await ctx.kv.get(requestKey)) {
    await ctx.kv.delete(flowKey(ctx));
    reply('这笔办理已经提交过，编号 ' + id + '。');
    return;
  }

  const summary = summaryOf(flow);
  const request = {
    id,
    conversationId: ctx.conversationId,
    senderId: ctx.senderId,
    kind: flow.kind,
    kindLabel: kindLabel(flow.kind),
    name: flow.name ?? '',
    contact: flow.contact ?? '',
    detail: flow.detail ?? '',
    summary,
    status: 'pending',
    createdAt: now,
  };
  const ticket = {
    id,
    conversationId: ctx.conversationId,
    senderId: ctx.senderId,
    text: summary,
    reason: '流程：' + kindLabel(flow.kind),
    status: 'open',
    createdAt: now,
  };

  // 工单给「人工工单」面板看，request 留完整审计字段；两者用同一个 id 关联。
  await ctx.kv.set(ticketKey(ctx), ticket, { ttlMs: TICKET_TTL_MS });
  await ctx.kv.set(requestKey, request, { ttlMs: REQUEST_TTL_MS });
  await ctx.kv.set(lastKey(ctx), id, { ttlMs: REQUEST_TTL_MS });
  await ctx.kv.delete(flowKey(ctx));
  reply(
    '已提交，编号 ' +
      id +
      '。管理员会在工坊「人工工单」里看到；发 /状态 可查看，发 /撤销 可撤回。',
  );
}

async function undoLast(ctx: MessageCtx): Promise<void> {
  const id = String((await ctx.kv.get(lastKey(ctx))) ?? '');
  if (!id) {
    reply('没有可撤销的提交。');
    return;
  }
  const request = (await ctx.kv.get('request:' + id)) as
    | { status?: string }
    | null;
  if (!request || request.status !== 'pending') {
    reply('最近一笔不是待处理状态，不能撤销。');
    return;
  }

  const now = Date.now();
  await ctx.kv.set(
    'request:' + id,
    { ...request, status: 'cancelled', cancelledAt: now },
    { ttlMs: REQUEST_TTL_MS },
  );
  const ticket = (await ctx.kv.get(ticketKey(ctx))) as
    | Record<string, unknown>
    | null;
  if (ticket?.id === id) {
    await ctx.kv.set(
      ticketKey(ctx),
      { ...ticket, status: 'cancelled', closedAt: now },
      { ttlMs: TICKET_TTL_MS },
    );
  }
  reply('已撤销 ' + id + '。');
}

async function showStatus(ctx: MessageCtx, flow: FlowState | null): Promise<void> {
  if (flow) {
    reply('当前办理：\n' + promptFor(flow));
    return;
  }
  const id = String((await ctx.kv.get(lastKey(ctx))) ?? '');
  if (!id) {
    reply('当前没有进行中的办理。发 /办理 开始。');
    return;
  }
  const request = (await ctx.kv.get('request:' + id)) as
    | { status?: string; summary?: string }
    | null;
  if (!request) {
    reply('最近提交的记录已过期。发 /办理 重新开始。');
    return;
  }
  reply(
    '最近提交：' +
      id +
      '\n状态：' +
      (request.status ?? '未知') +
      (request.summary ? '\n' + request.summary : ''),
  );
}

export default defineBot({
  async onMessage(ctx) {
    const raw = (ctx.text ?? '').trim();
    if (raw.length === 0) return;
    if (await handleBasic(ctx)) return;

    const text = commandOf(raw);
    const flow = await loadFlow(ctx);

    if (text === '/帮助' || text === '/help') {
      reply(HELP);
      return;
    }
    if (text === '/办理' || text === '/开始' || text === '/start') {
      if (flow) {
        reply('已有进行中的办理：\n' + promptFor(flow));
        return;
      }
      const next: FlowState = { step: 'kind', updatedAt: Date.now() };
      await saveFlow(ctx, next);
      reply(promptFor(next));
      return;
    }
    if (text === '/取消' || text === '/cancel') {
      await ctx.kv.delete(flowKey(ctx));
      reply('已取消本次办理。');
      return;
    }
    if (text === '/状态' || text === '/status') {
      await showStatus(ctx, flow);
      return;
    }
    if (text === '/撤销' || text === '/undo') {
      if (flow) {
        reply('先发 /取消 结束当前办理，再撤销已提交的记录。');
        return;
      }
      await undoLast(ctx);
      return;
    }

    if (!flow) {
      if (text.startsWith('/')) {
        reply('不认识的命令。\n' + HELP);
        return;
      }
      if (ctx.kind !== 'private') return;
      reply('发 /办理 开始新的办理。\n' + HELP);
      return;
    }

    if (flow.step === 'confirm' && (text === '/确认' || text === '/confirm')) {
      await submitFlow(ctx, flow);
      return;
    }
    if (text.startsWith('/')) {
      reply('当前正在办理，请按提示回复，或发 /取消。');
      return;
    }

    if (flow.step === 'kind') {
      const kind = kindOf(text);
      if (!kind) {
        reply('请回复数字 1-4 选择办理类型。');
        return;
      }
      flow.kind = kind;
      flow.step = 'name';
      await saveFlow(ctx, flow);
      reply(promptFor(flow));
      return;
    }

    if (flow.step === 'name') {
      const name = text.trim();
      if (name.length < 1 || name.length > 20) {
        reply('称呼需为 1-20 字，请重新发。');
        return;
      }
      flow.name = name;
      flow.step = 'contact';
      await saveFlow(ctx, flow);
      reply(promptFor(flow));
      return;
    }

    if (flow.step === 'contact') {
      const contact = normalizeContact(text);
      if (!isValidContact(contact)) {
        reply('手机号格式不对，请发 11 位手机号。');
        return;
      }
      flow.contact = contact;
      flow.step = 'detail';
      await saveFlow(ctx, flow);
      reply(promptFor(flow));
      return;
    }

    if (flow.step === 'detail') {
      const detail = text.trim();
      if (detail.length < 2 || detail.length > 200) {
        reply('事项需为 2-200 字，请重新发。');
        return;
      }
      flow.detail = detail;
      flow.step = 'confirm';
      await saveFlow(ctx, flow);
      reply(promptFor(flow));
      return;
    }

    reply(promptFor(flow));
  },
});
