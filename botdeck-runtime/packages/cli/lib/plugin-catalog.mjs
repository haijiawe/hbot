/**
 * 本地插件目录加载：只读 plugin.json，不加载插件代码。
 * 用于 botdeck check / run 校验 .botpkg 的 plugins.lock.json。
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { validatePluginManifest } from '@botdeck/spec'

export function readPluginCatalog(dir) {
  const root = resolve(String(dir || ''))
  if (!existsSync(root)) throw new Error(`插件目录不存在：${root}`)
  const entries = []
  for (const name of readdirSync(root, { withFileTypes: true })) {
    if (!name.isDirectory()) continue
    const file = join(root, name.name, 'plugin.json')
    if (!existsSync(file)) continue
    const raw = JSON.parse(readFileSync(file, 'utf8'))
    const validation = validatePluginManifest(raw)
    if (!validation.ok) throw new Error(`${file} 不合法：${validation.errors.join('；')}`)
    entries.push({ id: validation.manifest.id, version: validation.manifest.version, path: join(root, name.name) })
  }
  return entries
}
