/**
 * 受限代码执行器。
 *
 * 这不是“展示用的代码片段”，而是真正把项目工作区里的入口文件跑起来：
 * - 在临时目录写入项目文件；
 * - 用 python3 -I 或 node 执行一个最小 harness；
 * - harness 只注入 event 与 knowledge，不注入真实凭据；
 * - 超时、静态扫描危险导入、失败时保留 stderr。
 *
 * 它仍不是安全沙箱：没有容器级网络隔离，只能作为本地验收器。
 * 因此返回 engine:'code'，但 UI 不能把它说成生产运行时。
 */
import { spawn } from 'node:child_process'
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { buildStudioFiles, templateMeta } from './studio-files.mjs'

const TIMEOUT_MS = 3000
const MAX_OUTPUT = 6000

const DANGEROUS = [
  /\bimport\s+(os|sys|subprocess|socket|shutil|pathlib|urllib|requests|http|ftplib|ctypes|multiprocessing)\b/,
  /\bfrom\s+(os|subprocess|socket|shutil|pathlib|urllib|requests|http|ftplib|ctypes|multiprocessing)\b/,
  /\b(open|eval|exec|compile|__import__)\s*\(/,
  /\bchild_process\b|\bnode:(fs|child_process|net|http|https|tls|dgram|vm)\b/,
  /\brequire\s*\(\s*['"](fs|child_process|net|http|https|tls|dgram|vm)['"]\s*\)/,
  /\bprocess\.env\b/,
  /\bfetch\s*\(/,
]

const safeRel = (path) => {
  const value = String(path || '').replace(/\\/g, '/').replace(/^\.\//, '')
  if (!value || value.startsWith('/') || value.split('/').includes('..')) return null
  return value
}

const clip = (value, limit = MAX_OUTPUT) => {
  const text = String(value ?? '')
  return text.length > limit ? `${text.slice(0, limit)}\n…（已截断 ${text.length - limit} 字符）` : text
}

const scan = (files) => {
  const findings = []
  for (const file of files) {
    if (!['python', 'javascript'].includes(file.language)) continue
    const lines = String(file.content || '').split('\n')
    for (const rule of DANGEROUS) {
      if (rule.test(file.content)) findings.push(`${file.path}：命中受限执行规则 ${rule}`)
    }
    if (lines.some((line) => /^\s*#\s*!/.test(line))) findings.push(`${file.path}：不允许 shebang`)
  }
  return findings
}

const pythonHarness = `import importlib.util, json, sys, traceback

spec = importlib.util.spec_from_file_location("bot", "bot.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

class Knowledge:
    def __init__(self, hits):
        self.hits = hits
    def search(self, text):
        return self.hits

class Ctx:
    def __init__(self, hits, trace_id):
        self.knowledge = Knowledge(hits)
        self.trace_id = trace_id

event = json.loads(sys.stdin.read() or "{}")
hits = event.pop("__knowledge__", [])
try:
    result = module.handle(event, Ctx(hits, str(event.get("event_id", ""))))
    print("__BOTDECK_RESULT__" + json.dumps({"ok": True, "output": result}, ensure_ascii=False))
except Exception as err:
    print("__BOTDECK_RESULT__" + json.dumps({"ok": False, "error": f"{type(err).__name__}: {err}", "stderr": traceback.format_exc()}, ensure_ascii=False))
`

const nodeHarness = `import { handle } from "./handler.mjs";
import fs from "node:fs";
const payload = JSON.parse(fs.readFileSync(0, "utf8") || "{}");
const hits = payload.__knowledge__ || [];
const event = { ...payload };
delete event.__knowledge__;
const ctx = { knowledge: { search: async () => hits }, traceId: String(event.event_id || "") };
try {
  const output = await handle(event, ctx);
  console.log("__BOTDECK_RESULT__" + JSON.stringify({ ok: true, output }));
} catch (err) {
  console.log("__BOTDECK_RESULT__" + JSON.stringify({ ok: false, error: String(err && err.stack || err) }));
}
`

const validOutput = (output) => {
  if (!output || typeof output !== 'object') return false
  if (!['message', 'action', 'event'].includes(String(output.type || ''))) return false
  if (typeof output.text !== 'string' || !output.text.trim()) return false
  if (!output.trace_id) return false
  if (!output.done) return false
  return true
}

function runProcess(command, args, cwd, input) {
  return new Promise((resolve) => {
    const started = Date.now()
    const child = spawn(command, args, {
      cwd,
      env: {
        PATH: process.env.PATH || '/usr/local/bin:/usr/bin:/bin',
        LANG: 'C.UTF-8',
        LC_ALL: 'C.UTF-8',
        PYTHONIOENCODING: 'utf-8',
        NODE_NO_WARNINGS: '1',
      },
      stdio: ['pipe', 'pipe', 'pipe'],
    })
    let stdout = ''
    let stderr = ''
    let timedOut = false
    const timer = setTimeout(() => {
      timedOut = true
      child.kill('SIGKILL')
    }, TIMEOUT_MS)
    child.stdout.on('data', (chunk) => {
      stdout += chunk
      if (stdout.length > MAX_OUTPUT * 2) stdout = stdout.slice(-MAX_OUTPUT)
    })
    child.stderr.on('data', (chunk) => {
      stderr += chunk
      if (stderr.length > MAX_OUTPUT) stderr = stderr.slice(-MAX_OUTPUT)
    })
    child.on('error', (err) => {
      clearTimeout(timer)
      resolve({ code: -1, stdout, stderr: `${stderr}\n${err.message}`, timedOut, durationMs: Date.now() - started })
    })
    child.on('close', (code) => {
      clearTimeout(timer)
      resolve({ code, stdout, stderr, timedOut, durationMs: Date.now() - started })
    })
    if (input !== undefined) child.stdin.end(input)
  })
}

const publicTraces = (record, meta, extra) => [
  { label: '接收事件', detail: `channel=${extra.channel} · event_id=${extra.eventId}`, state: 'done' },
  { label: '执行入口', detail: `${meta.lang === 'node' ? 'Node' : 'Python'} · ${meta.entry}`, state: 'done' },
  { label: '运行结果', detail: extra.ok ? `输出 ${extra.type} · done` : extra.error, state: extra.ok ? 'done' : 'fail' },
]

export async function runGeneratedCode({ record, text = '', eventId = '', channel = '' }) {
  const meta = templateMeta(record.template)
  const files = Array.isArray(record.files) && record.files.length ? record.files : buildStudioFiles(record)
  const entry = files.find((x) => x.path === meta.entry)
  const dir = mkdtempSync(join(tmpdir(), 'botdeck-code-'))
  try {
    if (!entry) {
      return {
        ok: false,
        engine: 'code',
        status: 'fail',
        error: `工作区缺少入口 ${meta.entry}；先让 Agent 生成代码。`,
        stdout: '',
        stderr: '',
        durationMs: 0,
        trace: [{ label: '执行入口', detail: `缺少 ${meta.entry}`, state: 'fail' }],
      }
    }
    const findings = scan(files)
    if (findings.length) {
      return {
        ok: false,
        engine: 'code',
        status: 'blocked',
        error: findings.join('；'),
        stdout: '',
        stderr: '',
        durationMs: 0,
        trace: [{ label: '静态检查', detail: findings.join('；'), state: 'fail' }],
      }
    }
    for (const file of files) {
      const rel = safeRel(file.path)
      if (!rel) {
        return { ok: false, engine: 'code', status: 'fail', error: `非法文件路径 ${file.path}`, trace: [] }
      }
      const full = join(dir, rel)
      mkdirSync(dirname(full), { recursive: true })
      writeFileSync(full, String(file.content || ''))
    }
    const hits = (record.surface?.knowledge || []).slice(0, 3).map((x) => ({
      chunk: `${record.name} · ${x.name}`,
      score: 0.9,
      text: `${x.name}：先核对用户信息与单号；资料齐全后进入审核，具体时效以受理页为准。`,
    }))
    const id = String(eventId || `trial-${record.id}-${Date.now().toString(36)}`).slice(0, 80)
    const event = {
      event_id: id,
      channel: String(channel || record.channels?.[0] || 'internal'),
      text: String(text || '').slice(0, 500),
      user_id: 'trial-user',
      group_id: '',
      __knowledge__: hits,
    }
    let result
    if (meta.lang === 'node') {
      writeFileSync(join(dir, 'harness.mjs'), nodeHarness)
      result = await runProcess('node', ['--no-warnings', 'harness.mjs'], dir, JSON.stringify(event))
    } else {
      writeFileSync(join(dir, 'harness.py'), pythonHarness)
      result = await runProcess('python3', ['-I', 'harness.py'], dir, JSON.stringify(event))
    }
    const marker = '__BOTDECK_RESULT__'
    const line = result.stdout.split(/\r?\n/).find((x) => x.startsWith(marker))
    let parsed = null
    if (line) {
      try {
        parsed = JSON.parse(line.slice(marker.length))
      } catch {
        parsed = null
      }
    }
    const output = parsed?.ok ? parsed.output : null
    const ok = !!output && validOutput(output)
    const error = result.timedOut
      ? `执行超过 ${TIMEOUT_MS}ms，已终止`
      : parsed?.error || (!ok ? `入口没有返回合法结果：${clip(result.stderr || result.stdout || '空输出', 1000)}` : '')
    return {
      ok,
      engine: 'code',
      status: ok ? 'ok' : error.includes('受限') ? 'blocked' : 'degraded',
      entry: meta.entry,
      lang: meta.lang,
      output,
      stdout: clip(result.stdout),
      stderr: clip(result.stderr),
      exitCode: result.code,
      durationMs: result.durationMs,
      error,
      trace: publicTraces(record, meta, {
        channel: event.channel,
        eventId: id,
        ok,
        type: output?.type || '—',
        error: error || '—',
      }),
    }
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

/** 同一 event 连跑两次，验证生成代码的确定性。 */
export async function probeGeneratedCode({ record, text = '', eventId = '' }) {
  const id = String(eventId || `probe-${record.id}-contract`).slice(0, 80)
  const first = await runGeneratedCode({ record, text, eventId: id })
  const second = first.ok ? await runGeneratedCode({ record, text, eventId: id }) : null
  const firstText = first.output ? JSON.stringify(first.output) : ''
  const secondText = second?.output ? JSON.stringify(second.output) : ''
  return {
    first,
    second,
    idempotent: !!firstText && firstText === secondText,
    ok: first.ok && !!second?.ok && firstText === secondText,
  }
}
