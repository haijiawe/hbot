/**
 * botdeck init 的最小脚手架。
 *
 * 不复制开发端的模板库，只生成符合公开契约的 manifest / 入口 / 用例 / README。
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'

const templatePath = (name) => new URL(`../templates/${name}`, import.meta.url)

function slugify(value) {
  const slug = String(value || '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 30)
  return /^[a-z]/.test(slug) ? slug : `bot-${slug || 'local'}`
}

function readTemplate(name) {
  return readFileSync(templatePath(name), 'utf8')
}

export function scaffoldProject(target, { name, lang = 'node', force = false } = {}) {
  const dir = resolve(target || '.')
  if (existsSync(join(dir, 'manifest.json')) && !force) {
    throw new Error(`目录已有 manifest.json，拒绝覆盖：${dir}（需要覆盖请加 --force）`)
  }
  const id = slugify(basename(dir) || name || 'bot')
  const displayName = String(name || basename(dir) || id).trim() || id
  const entry = lang === 'python' ? 'bot.py' : 'handler.mjs'
  const manifest = {
    schemaVersion: 'botdeck/v1',
    id,
    version: '0.1.0',
    name: displayName,
    type: 'chat',
    runtime: {
      protocol: 'v1',
      lang,
      entry,
      engine: 'open-runtime',
    },
    channels: [{ name: 'local', mode: 'internal' }],
    capabilities: [
      { id: 'knowledge.search', provider: 'builtin' },
      { id: 'handoff', provider: 'builtin' },
    ],
    plugins: [],
    limits: { max_steps: 8, max_cost_usd: 0.05, timeout_seconds: 30, concurrency: 20 },
    policy: { data_class: 'internal', allow_network: false, requires_approval: [] },
  }
  const files = {
    'tests/cases.json': JSON.stringify([
      {
        event_id: `e-${id}-1`,
        channel: 'local',
        input: '你好，介绍一下你能做什么',
        expect: { type: 'message', done: true, handoff: false },
      },
      {
        event_id: `e-${id}-1`,
        channel: 'local',
        input: '你好，介绍一下你能做什么',
        expect: { type: 'message', done: true, idempotent: true },
        note: '同一 event_id 重放，结果必须一致',
      },
    ], null, 2) + '\n',
    'README.md': `# ${displayName}\n\n由 \`botdeck init\` 生成的最小 Bot 项目。\n\n## 运行\n\n\`\`\`bash\nbotdeck check .\nbotdeck dev . --port 8789\nbotdeck package .\nbotdeck run .botpkg\n\`\`\`\n`,
  }

  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`)
  const handler = readTemplate(lang === 'python' ? 'bot.py' : 'handler.mjs').replaceAll('__NAME__', displayName)
  writeFileSync(join(dir, entry), handler)
  mkdirSync(join(dir, 'tests'), { recursive: true })
  for (const [path, content] of Object.entries(files)) writeFileSync(join(dir, path), content)

  return { ok: true, dir, id, name: displayName, lang, entry }
}
