// 审批流：发起、列表、通过/驳回。数据只落在本会话 KV，不接飞书/企微审批 API。
//
// 审批人来自功能配置 `workflow.approvers`（平台 senderId 列表）。为空时只能
// 发起和查看，不能审批；默认禁止发起人审批自己的单，除非显式打开
// `allowSelfApprove`。这样脚手架不会默认把“自己批自己”变成正常路径。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_APPROVALS = 50;
const MAX_TITLE_CHARS = 80;
const MAX_DETAIL_CHARS = 500;
const MAX_NOTE_CHARS = 200;

type ApprovalStatus = 'pending' | 'approved' | 'rejected';

interface Approval {
  id: string;
  title: string;
  detail: string;
  requester: string;
  status: ApprovalStatus;
  at: number;
  decidedBy?: string;
  decidedAt?: number;
  note?: string;
}

function configOf(value: unknown): { approvers: string[]; allowSelfApprove: boolean } {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) {
    return { approvers: [], allowSelfApprove: false };
  }
  const raw = value as Record<string, unknown>;
  return {
    approvers: Array.isArray(raw.approvers)
      ? raw.approvers.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
      : [],
    allowSelfApprove: raw.allowSelfApprove === true,
  };
}

function approvalsOf(value: unknown): Approval[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Approval => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Approval>;
    return (
      typeof item.id === 'string' &&
      typeof item.title === 'string' &&
      typeof item.detail === 'string' &&
      typeof item.requester === 'string' &&
      (item.status === 'pending' || item.status === 'approved' || item.status === 'rejected') &&
      typeof item.at === 'number'
    );
  });
}

function approvalId(now: number): string {
  return 'A' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function statusLabel(status: ApprovalStatus): string {
  if (status === 'approved') return '已通过';
  if (status === 'rejected') return '已驳回';
  return '待审批';
}

export const workflowFeature: FeatureModule = {
  id: 'workflow',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const key = 'approvals:' + ctx.conversationId;
    const approvals = approvalsOf(await ctx.kv.get(key));
    const config = configOf(ctx.feature.config('workflow'));
    const args = (ctx.command?.args ?? '').trim();

    if (name === '发起审批') {
      const separator = args.includes('|') ? '|' : args.includes('｜') ? '｜' : '';
      if (separator.length === 0) {
        reply('用法：/发起审批 <标题>|<说明>。');
        return;
      }
      const [titleRaw, ...detailParts] = args.split(separator);
      const title = (titleRaw ?? '').trim().slice(0, MAX_TITLE_CHARS);
      const detail = detailParts.join(separator).trim().slice(0, MAX_DETAIL_CHARS);
      if (title.length === 0) {
        reply('审批标题不能为空。用法：/发起审批 <标题>|<说明>。');
        return;
      }
      if (approvals.filter((approval) => approval.status === 'pending').length >= MAX_APPROVALS) {
        reply('待审批单已到 ' + MAX_APPROVALS + ' 条上限，请先处理旧单。');
        return;
      }
      const id = approvalId(ctx.receivedAt);
      approvals.push({
        id,
        title,
        detail: detail.length > 0 ? detail : '（未填写说明）',
        requester: ctx.senderId,
        status: 'pending',
        at: ctx.receivedAt,
      });
      await ctx.kv.set(key, approvals.slice(-MAX_APPROVALS), { ttlMs: TTL_MS });
      reply('已提交审批 ' + id + '：' + title + '。审批人可发 /审批 ' + id + ' 通过。');
      return;
    }

    if (name === '审批列表') {
      const pending = approvals.filter((approval) => approval.status === 'pending');
      if (pending.length === 0) {
        reply('当前没有待审批单。');
        return;
      }
      const lines = pending.map(
        (approval) => '  ' + approval.id + ' ' + approval.title + '（发起人 ' + approval.requester + '）',
      );
      reply('待审批 ' + pending.length + ' 条：\n' + lines.join('\n'));
      return;
    }

    if (name === '我的审批') {
      const mine = approvals.filter((approval) => approval.requester === ctx.senderId);
      if (mine.length === 0) {
        reply('你还没有发起过审批。发 /发起审批 <标题>|<说明>。');
        return;
      }
      reply(
        '你发起的审批：\n' +
          mine
            .slice(-10)
            .reverse()
            .map((approval) => '  ' + approval.id + ' [' + statusLabel(approval.status) + '] ' + approval.title)
            .join('\n'),
      );
      return;
    }

    if (name === '审批') {
      const parts = args.split(/\s+/).filter((part) => part.length > 0);
      const id = parts[0] ?? '';
      const decision = parts[1] ?? '';
      const approval = approvals.find((item) => item.id === id);
      if (approval === undefined) {
        reply('用法：/审批 <ID> 通过|驳回 [备注]。');
        return;
      }
      if (approval.status !== 'pending') {
        reply('这条审批已经是「' + statusLabel(approval.status) + '」，不能重复处理。');
        return;
      }
      if (config.approvers.length === 0) {
        reply('还没有配置审批人。请项目管理员在 workflow.approvers 里填审批人的平台 ID。');
        return;
      }
      if (!config.approvers.includes(ctx.senderId)) {
        reply('你不在审批人名单里。');
        return;
      }
      if (!config.allowSelfApprove && approval.requester === ctx.senderId) {
        reply('不能审批自己发起的单；请换一位审批人。');
        return;
      }
      if (decision !== '通过' && decision !== '驳回') {
        reply('用法：/审批 <ID> 通过|驳回 [备注]。');
        return;
      }
      approval.status = decision === '通过' ? 'approved' : 'rejected';
      approval.decidedBy = ctx.senderId;
      approval.decidedAt = ctx.receivedAt;
      approval.note = parts.slice(2).join(' ').slice(0, MAX_NOTE_CHARS) || undefined;
      await ctx.kv.set(key, approvals.slice(-MAX_APPROVALS), { ttlMs: TTL_MS });
      reply('审批 ' + approval.id + ' 已' + (decision === '通过' ? '通过' : '驳回') + '。');
    }
  },
};

export default workflowFeature;
