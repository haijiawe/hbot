/**
 * .botpkg 打包与解包。
 *
 * 格式：ZIP，根目录必须有 manifest.json 与 botpkg.json。
 * 不写入任何开发端数据；包内只保留项目文件与公开元数据。
 */
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, isAbsolute, join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { execFileSync } from 'node:child_process'
import { assertSafeRelativePath, createPackageMeta, createPluginsLock, readJson, validatePackageMeta, validatePluginsLock } from '../spec/index.mjs'
import { inspectProject } from './index.mjs'

const SKIP = new Set(['.git', 'node_modules', '.botpkg', '__pycache__', '.pytest_cache'])
const PACKAGE_META = 'botpkg.json'
const PLUGIN_LOCK = 'plugins.lock.json'

function ensureFile(file, label) {
  if (!existsSync(file)) throw new Error(`${label} 不存在：${file}`)
}

function listProjectFiles(dir, prefix = '') {
  const list = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (SKIP.has(entry.name) || entry.name.endsWith('.botpkg') || entry.name.endsWith('.pyc')) continue
    const rel = prefix ? `${prefix}/${entry.name}` : entry.name
    const full = join(dir, entry.name)
    if (entry.isDirectory()) list.push(...listProjectFiles(full, rel))
    else if (entry.isFile()) list.push(rel)
  }
  return list
}

export function packProject(dir, outFile) {
  const project = inspectProject(dir)
  if (!project.ok) throw new Error(`项目检查未通过：${project.errors.join('；')}`)
  const out = resolve(outFile || `${project.manifest.id}.botpkg`)
  mkdirSync(dirname(out), { recursive: true })
  if (existsSync(out)) rmSync(out)

  const staging = mkdtempSync(join(tmpdir(), 'botdeck-pack-'))
  try {
    cpSync(project.dir, staging, {
      recursive: true,
      filter: (source) => {
        const name = source.split(/[\\/]/).pop() || ''
        return !SKIP.has(name) && !name.endsWith('.botpkg') && !name.endsWith('.pyc')
      },
    })
    const lock = createPluginsLock(project.manifest)
    if (lock) writeFileSync(join(staging, PLUGIN_LOCK), `${JSON.stringify(lock, null, 2)}\n`)
    const files = listProjectFiles(staging)
    const meta = createPackageMeta(project.manifest, files)
    const metaValidation = validatePackageMeta(meta)
    if (!metaValidation.ok) throw new Error(metaValidation.errors.join('；'))
    writeFileSync(join(staging, PACKAGE_META), `${JSON.stringify(meta, null, 2)}\n`)
    execFileSync('zip', ['-qr', out, '.'], { cwd: staging, stdio: 'pipe' })
    if (!existsSync(out)) throw new Error(`打包失败：${out}`)
    return { ok: true, file: out, meta, size: statSync(out).size }
  } finally {
    rmSync(staging, { recursive: true, force: true })
  }
}

export function listPackageEntries(file) {
  ensureFile(file, 'Bot 包')
  const output = execFileSync('unzip', ['-Z1', file], { encoding: 'utf8' })
  return output.split('\n').map((line) => line.trim()).filter(Boolean)
}

function assertPluginLock(manifest, lock) {
  const declared = Array.isArray(manifest?.plugins) ? manifest.plugins : []
  if (declared.length && !lock) throw new Error('manifest 声明了插件，但 Bot 包缺少 plugins.lock.json')
  if (!declared.length && lock?.plugins?.length) throw new Error('Bot 包含插件锁，但 manifest 未声明插件')
  if (!lock) return
  const locked = new Map(lock.plugins.map((plugin) => [plugin.id, plugin]))
  for (const plugin of declared) {
    const item = locked.get(plugin.id)
    if (!item) throw new Error(`插件锁缺少 ${plugin.id}`)
    if (plugin.version && item.version !== plugin.version) throw new Error(`插件 ${plugin.id} 版本不一致：${plugin.version} / ${item.version}`)
  }
  for (const plugin of lock.plugins) {
    if (!declared.some((item) => item.id === plugin.id)) throw new Error(`插件锁包含未声明插件 ${plugin.id}`)
  }
}

export function readPackageMeta(file) {
  ensureFile(file, 'Bot 包')
  const entries = listPackageEntries(file)
  for (const entry of entries) {
    if (entry.startsWith('/') || entry.split('/').includes('..')) throw new Error(`Bot 包包含不安全路径：${entry}`)
  }
  let raw
  try {
    raw = JSON.parse(execFileSync('unzip', ['-p', file, PACKAGE_META], { encoding: 'utf8' }))
  } catch {
    throw new Error('Bot 包缺少 botpkg.json')
  }
  const validation = validatePackageMeta(raw)
  if (!validation.ok) throw new Error(`botpkg.json 不合法：${validation.errors.join('；')}`)
  let lock = null
  if (entries.includes(PLUGIN_LOCK)) {
    try {
      lock = JSON.parse(execFileSync('unzip', ['-p', file, PLUGIN_LOCK], { encoding: 'utf8' }))
    } catch {
      throw new Error('plugins.lock.json 解析失败')
    }
    const lockValidation = validatePluginsLock(lock)
    if (!lockValidation.ok) throw new Error(`plugins.lock.json 不合法：${lockValidation.errors.join('；')}`)
    lock = lockValidation.lock
  }
  return { meta: validation.meta, entries, lock }
}

export function unpackPackage(file) {
  const packageInfo = readPackageMeta(file)
  const dir = mkdtempSync(join(tmpdir(), 'botdeck-run-'))
  try {
    execFileSync('unzip', ['-q', file, '-d', dir], { stdio: 'pipe' })
    const manifest = readJson(join(dir, 'manifest.json'))
    const project = inspectProject(dir)
    if (!project.ok) throw new Error(`Bot 包内容未通过检查：${project.errors.join('；')}`)
    if (project.manifest.id !== manifest.id) throw new Error('Bot 包 manifest 不一致')
    assertPluginLock(project.manifest, packageInfo.lock)
    return {
      dir,
      meta: packageInfo.meta,
      project,
      lock: packageInfo.lock,
      cleanup: () => rmSync(dir, { recursive: true, force: true }),
    }
  } catch (err) {
    rmSync(dir, { recursive: true, force: true })
    throw err
  }
}

export function isPackageFile(file) {
  return isAbsolute(file) && file.endsWith('.botpkg') && existsSync(file)
}
