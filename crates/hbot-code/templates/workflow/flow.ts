// 办理流程的槽位定义与校验：真实项目按业务替换字段和提示语。
export type FlowStep = 'kind' | 'name' | 'contact' | 'detail' | 'confirm';

export interface FlowState {
  step: FlowStep;
  kind?: string;
  name?: string;
  contact?: string;
  detail?: string;
  updatedAt: number;
}

export const FLOW_TTL_MS = 2 * 60 * 60 * 1000;

export const KIND_OPTIONS = [
  { key: '1', id: 'refund', label: '退款', detailPrompt: '请发订单号和退款原因。' },
  { key: '2', id: 'expense', label: '报销', detailPrompt: '请发金额和报销事由。' },
  { key: '3', id: 'appointment', label: '预约', detailPrompt: '请发期望时间和预约事项。' },
  { key: '4', id: 'other', label: '其他', detailPrompt: '请描述要办理的事项。' },
];

export function kindOf(input: string): string | null {
  const match = KIND_OPTIONS.find(
    (option) => option.key === input || option.id === input || option.label === input,
  );
  return match ? match.id : null;
}

export function kindLabel(kind: string | undefined): string {
  const match = KIND_OPTIONS.find((option) => option.id === kind);
  return match ? match.label : '未选';
}

export function detailPrompt(kind: string | undefined): string {
  const match = KIND_OPTIONS.find((option) => option.id === kind);
  return match ? match.detailPrompt : '请描述要办理的事项。';
}

export function promptFor(flow: FlowState): string {
  switch (flow.step) {
    case 'kind':
      return (
        '请选择办理类型：\n' +
        KIND_OPTIONS.map((option) => option.key + '. ' + option.label).join('\n') +
        '\n回复数字。'
      );
    case 'name':
      return '请发称呼（1-20 字）。';
    case 'contact':
      return '请发联系电话（11 位手机号）。';
    case 'detail':
      return detailPrompt(flow.kind);
    case 'confirm':
      return (
        '请确认：\n' +
        summaryOf(flow) +
        '\n回复 /确认 提交，或 /取消 放弃。'
      );
    default:
      return '请按提示回复，或发 /取消。';
  }
}

export function summaryOf(flow: FlowState): string {
  return [
    '类型：' + kindLabel(flow.kind),
    '称呼：' + (flow.name ?? '未填'),
    '联系电话：' + (flow.contact ?? '未填'),
    '事项：' + (flow.detail ?? '未填'),
  ].join('\n');
}

export function normalizeContact(input: string): string {
  return input.replace(/[\s-]/g, '').trim();
}

export function isValidContact(input: string): boolean {
  return /^1[3-9]\d{9}$/.test(input);
}
