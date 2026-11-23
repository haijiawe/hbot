/**
 * .botpkg 插件锁解析。
 *
 * 锁只声明“需要哪个插件、什么版本”，不携带插件代码；
 * 具体插件由运行环境提供，缺失或不匹配必须明确报错，不能静默降级。
 */
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { validatePluginsLock } from '../spec/index.mjs'

export const PLUGIN_LOCK_FILE = 'plugins.lock.json'

export function readPluginsLock(projectDir) {
  const file = join(String(projectDir || ''), PLUGIN_LOCK_FILE)
  if (!existsSync(file)) return null
  let lock
  try {
    lock = JSON.parse(readFileSync(file, 'utf8'))
  } catch (err) {
    throw new Error(`插件锁解析失败：${err.message}`)
  }
  const validation = validatePluginsLock(lock)
  if (!validation.ok) throw new Error(`插件锁不合法：${validation.errors.join('；')}`)
  return validation.lock
}

export function resolvePluginLock(lock, catalog = []) {
  if (!lock) return { ok: true, lock: null, resolved: [], missing: [], mismatched: [], skipped: [] }
  const entries = Array.isArray(catalog) ? catalog : []
  const resolved = []
  const missing = []
  const mismatched = []
  const skipped = []
  for (const plugin of lock.plugins || []) {
    if (plugin.enabled === false) {
      skipped.push({ id: plugin.id, version: plugin.version, reason: 'disabled' })
      continue
    }
    const candidates = entries.filter((entry) => entry?.id === plugin.id)
    if (!candidates.length) {
      missing.push({ id: plugin.id, version: plugin.version })
      continue
    }
    const matched = candidates.find((entry) => String(entry.version || '') === plugin.version)
    if (!matched) {
      mismatched.push({
        id: plugin.id,
        expected: plugin.version,
        actual: candidates.map((entry) => entry.version).filter(Boolean),
      })
      continue
    }
    resolved.push({ id: plugin.id, version: plugin.version, path: matched.path || '' })
  }
  return {
    ok: missing.length === 0 && mismatched.length === 0,
    lock,
    resolved,
    missing,
    mismatched,
    skipped,
  }
}
