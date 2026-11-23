// __NAME__ · 契约 v1 · Node 运行时
// 只处理已订阅的事件；输出 type / text / blocks / done / usage / trace_id。
const DESIGN = {
  objective: '把用户问题回答清楚；没有依据就转人工。',
  fallback: '这个问题我暂时没有可靠依据，先帮你转人工确认。',
  intents: [
    {
      id: 'refund',
      keywords: ['退款', '退货', '到账', '售后'],
      reply: '先核对订单号和退款原因；具体到账时效以受理页为准。',
      handoff: true,
    },
  ],
};

const NAME = '__NAME__';

const matchIntent = (text) =>
  DESIGN.intents.find((intent) => intent.keywords.some((word) => text.includes(word)));

export async function handle(event, ctx) {
  const text = String(event?.text || '').slice(0, 500);
  const traceId = ctx?.traceId || event?.event_id || '';

  if (/(你好|hi|hello|在吗)/i.test(text)) {
    return {
      type: 'message',
      text: `你好，我是${NAME}。可以直接说问题，我会先查资料再回复。`,
      blocks: [],
      done: true,
      usage: { steps: 1, cost_usd: 0 },
      trace_id: traceId,
      handoff: false,
    };
  }

  const intent = matchIntent(text);
  if (intent) {
    return {
      type: 'message',
      text: intent.reply,
      blocks: [],
      done: true,
      usage: { steps: 1, cost_usd: 0 },
      trace_id: traceId,
      handoff: intent.handoff,
    };
  }

  return {
    type: 'message',
    text: DESIGN.fallback,
    blocks: [],
    done: true,
    usage: { steps: 1, cost_usd: 0 },
    trace_id: traceId,
    handoff: true,
  };
}
