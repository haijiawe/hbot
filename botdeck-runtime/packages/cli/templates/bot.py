"""__NAME__ · 契约 v1 · Python 运行时

只处理已订阅的事件；输出 type / text / blocks / done / usage / trace_id。
"""
from __future__ import annotations

DESIGN = {
    "objective": "把用户问题回答清楚；没有依据就转人工。",
    "fallback": "这个问题我暂时没有可靠依据，先帮你转人工确认。",
    "intents": [
        {
            "id": "refund",
            "keywords": ["退款", "退货", "到账", "售后"],
            "reply": "先核对订单号和退款原因；具体到账时效以受理页为准。",
            "handoff": True,
        },
    ],
}
NAME = "__NAME__"


def _intent(text):
    for item in DESIGN["intents"]:
        if any(word in text for word in item["keywords"]):
            return item
    return None


def handle(event, ctx):
    text = str(event.get("text", ""))[:500]
    trace_id = str(getattr(ctx, "trace_id", "") or event.get("event_id", ""))

    if any(word in text.lower() for word in ("你好", "hi", "hello", "在吗")):
        return {
            "type": "message",
            "text": f"你好，我是{NAME}。可以直接说问题，我会先查资料再回复。",
            "blocks": [],
            "done": True,
            "usage": {"steps": 1, "cost_usd": 0},
            "trace_id": trace_id,
            "handoff": False,
        }

    intent = _intent(text)
    if intent:
        return {
            "type": "message",
            "text": intent["reply"],
            "blocks": [],
            "done": True,
            "usage": {"steps": 1, "cost_usd": 0},
            "trace_id": trace_id,
            "handoff": bool(intent["handoff"]),
        }

    return {
        "type": "message",
        "text": DESIGN["fallback"],
        "blocks": [],
        "done": True,
        "usage": {"steps": 1, "cost_usd": 0},
        "trace_id": trace_id,
        "handoff": True,
    }
