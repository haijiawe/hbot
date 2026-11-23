"""BotDeck 开源运行时的 Python 入口适配器。

只接收一个事件 JSON，调用项目入口的 handle(event, ctx)，把结构化结果写回 stdout。
项目自身的 print 输出会被转到 stderr，避免污染协议输出。
"""
from __future__ import annotations

import contextlib
import importlib.util
import json
import os
import sys
import traceback


class Knowledge:
    def __init__(self, items):
        self.items = [item for item in items if isinstance(item, dict)]

    def search(self, text):
        query = str(text or "")
        hits = []
        for item in self.items:
            haystack = f"{item.get('chunk', '')}\n{item.get('text', '')}"
            if query and any(part and part in haystack for part in query.split()):
                hits.append(item)
        return hits[:3]


class Context:
    def __init__(self, event, project_dir):
        self.trace_id = str(event.get("event_id") or event.get("trace_id") or "")
        self.traceId = self.trace_id
        self.event_id = str(event.get("event_id") or self.trace_id)
        self.config = {}
        self.knowledge = Knowledge(_load_knowledge(project_dir))


def _load_knowledge(project_dir):
    path = os.path.join(project_dir, "knowledge.json")
    if not os.path.exists(path):
        return []
    try:
        with open(path, "r", encoding="utf-8") as handle:
            data = json.load(handle)
        return data if isinstance(data, list) else data.get("items", [])
    except Exception:
        return []


def _load_module(project_dir, entry):
    path = os.path.join(project_dir, entry)
    if not os.path.exists(path):
        raise FileNotFoundError(f"入口不存在：{entry}")
    if project_dir not in sys.path:
        sys.path.insert(0, project_dir)
    spec = importlib.util.spec_from_file_location("botdeck_entry", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"无法加载入口：{entry}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    if len(sys.argv) < 3:
        print(json.dumps({"ok": False, "error": "用法：python_runner.py <project> <entry>"}))
        return 1
    project_dir = os.path.abspath(sys.argv[1])
    entry = sys.argv[2]
    raw = sys.stdin.read() or "{}"
    try:
        event = json.loads(raw)
        if not isinstance(event, dict):
            raise ValueError("事件必须是 JSON 对象")
        with contextlib.redirect_stdout(sys.stderr):
            module = _load_module(project_dir, entry)
            handler = getattr(module, "handle", None) or getattr(module, "run", None)
            if not callable(handler):
                raise RuntimeError("入口必须导出 handle(event, ctx) 或 run(event, ctx)")
            result = handler(event, Context(event, project_dir))
        if not isinstance(result, dict):
            raise ValueError("入口必须返回对象")
        result.setdefault("trace_id", str(event.get("event_id") or ""))
        result.setdefault("type", "message")
        result.setdefault("done", True)
        print(json.dumps({"ok": True, "result": result}, ensure_ascii=False, default=str))
        return 0
    except Exception as err:
        print(json.dumps({
            "ok": False,
            "error": str(err),
            "traceback": traceback.format_exc(limit=4),
        }, ensure_ascii=False), file=sys.stdout)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
