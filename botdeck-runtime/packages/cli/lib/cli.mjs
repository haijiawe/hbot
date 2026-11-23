#!/usr/bin/env node
/**
 * BotDeck 开发者 CLI。
 *
 * 只调用公开 packages，不读取闭源开发端。
 */
import { existsSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { parseArgs } from './args.mjs'
import { scaffoldProject } from './scaffold.mjs'
import { checkProject, createRuntimeServer, inspectProject } from '@botdeck/runtime'
import { isPackageFile, packProject, unpackPackage } from '@botdeck/runtime/package'
import { readPluginsLock, resolvePluginLock } from '@botdeck/runtime/plugin-lock'
import { readPluginCatalog } from './plugin-catalog.mjs'

const HELP = `botdeck · Bot 运行时 CLI

用法：
  botdeck init <目录> [--name 名称] [--lang node|python] [--force]
  botdeck dev <目录> [--port 8789] [--host 127.0.0.1]
  botdeck check <目录|.botpkg> [--json] [--plugin-catalog 目录] [--strict-plugins]
  botdeck package <目录> [--out xxx.botpkg]
  botdeck run <目录|.botpkg> [--json] [--serve --port 8789] [--plugin-catalog 目录] [--strict-plugins]

边界：init/check/package/run 只处理公开 manifest 与项目文件；不依赖 src/ 或 server/。
`

function printCheck(report) {
  for (const check of report.checks) {
    const mark = check.state === 'pass' ? '✓' : check.state === 'fail' ? '✗' : '·'
    const label = String(check.label || check.key).padEnd(8, ' ')
    console.log(`${mark} ${label} ${check.detail}`)
  }
  console.log(report.ok ? `\n通过 ${report.checks.filter((x) => x.state === 'pass').length}/${report.checks.length}` : `\n未通过 ${report.checks.filter((x) => x.state !== 'pass').length}/${report.checks.length}`)
}

async function withTarget(target, callback) {
  const input = resolve(String(target || '.'))
  if (!existsSync(input)) throw new Error(`路径不存在：${input}`)
  if (isPackageFile(input)) {
    const unpacked = unpackPackage(input)
    try {
      return await callback(unpacked.dir, unpacked)
    } finally {
      unpacked.cleanup()
    }
  }
  return callback(input, null)
}

function resolveTargetPlugins(flags, dir) {
  let lock
  try {
    lock = readPluginsLock(dir)
  } catch (err) {
    console.log(`✗ 插件锁    ${err.message}`)
    process.exitCode = 1
    return { ok: false, error: err.message }
  }
  if (!lock) return { ok: true, lock: null, skipped: true }
  if (!flags['plugin-catalog']) {
    const label = `${lock.plugins.length} 个 · 未提供 --plugin-catalog，未解析`
    if (flags['strict-plugins']) {
      console.log(`✗ 插件锁    ${label}`)
      process.exitCode = 1
      return { ok: false, lock, unresolved: true }
    }
    console.log(`· 插件锁    ${label}`)
    return { ok: true, lock, unresolved: true }
  }
  let catalog
  try {
    catalog = readPluginCatalog(flags['plugin-catalog'])
  } catch (err) {
    console.log(`✗ 插件锁    ${err.message}`)
    process.exitCode = 1
    return { ok: false, error: err.message }
  }
  const result = resolvePluginLock(lock, catalog)
  if (result.ok) {
    const list = result.resolved.map((plugin) => `${plugin.id}@${plugin.version}`).join('、')
    console.log(`✓ 插件锁    ${lock.plugins.length} 个 · 已解析 ${list}${result.skipped.length ? ` · 跳过 ${result.skipped.length}` : ''}`)
  } else {
    const missing = result.missing.map((plugin) => `${plugin.id}@${plugin.version}`)
    const mismatched = result.mismatched.map((plugin) => `${plugin.id} 需要 ${plugin.expected}，目录为 ${plugin.actual.join('/')}`)
    console.log(`✗ 插件锁    ${[...missing, ...mismatched].join('；')}`)
    process.exitCode = 1
  }
  return result
}

async function commandInit(flags, positionals) {
  const target = positionals[0] || '.'
  const lang = String(flags.lang || 'node')
  if (!['node', 'python'].includes(lang)) throw new Error('--lang 只能是 node 或 python')
  const result = scaffoldProject(target, { name: flags.name, lang, force: flags.force === true })
  console.log(`已生成 Bot 项目：${result.dir}`)
  console.log(`  manifest  ${result.id} · ${result.name} · ${result.lang} · ${result.entry}`)
  console.log('\n下一步：')
  console.log(`  botdeck check ${target}`)
  console.log(`  botdeck dev ${target} --port 8789`)
  console.log(`  botdeck package ${target}`)
}

async function commandCheck(flags, positionals) {
  const target = positionals[0] || '.'
  return withTarget(target, async (dir) => {
    const report = await checkProject(dir)
    const pluginResult = resolveTargetPlugins(flags, dir)
    if (flags.json) console.log(JSON.stringify({ ok: report.ok && pluginResult.ok, checks: report.checks, plugins: pluginResult }, null, 2))
    else {
      printCheck(report)
      if (!pluginResult.ok) console.log('\n总结果：未通过（插件锁）')
    }
    if (!report.ok || !pluginResult.ok) process.exitCode = 1
    return report
  })
}

async function commandPackage(flags, positionals) {
  const target = positionals[0] || '.'
  const project = inspectProject(resolve(target))
  if (!project.ok) throw new Error(project.errors.join('；'))
  const out = flags.out ? resolve(flags.out) : join(process.cwd(), `${project.manifest.id}.botpkg`)
  const result = packProject(project.dir, out)
  console.log(`已打包 ${result.meta.files.length} 个文件 → ${result.file}`)
  console.log(`  ${project.manifest.id}@${project.manifest.version} · ${(result.size / 1024).toFixed(1)} KB`)
  return result
}

async function commandRun(flags, positionals) {
  const target = positionals[0] || '.'
  return withTarget(target, async (dir, unpacked) => {
    const report = await checkProject(dir)
    const pluginResult = resolveTargetPlugins(flags, dir)
    if (flags.json) console.log(JSON.stringify({ ok: report.ok && pluginResult.ok, checks: report.checks, plugins: pluginResult }, null, 2))
    else {
      if (unpacked) console.log(`Bot 包：${basename(String(target))}`)
      printCheck(report)
      if (!pluginResult.ok) console.log('\n总结果：未通过（插件锁）')
    }
    if (!report.ok || !pluginResult.ok) {
      process.exitCode = 1
      return report
    }
    if (flags.serve) {
      const port = Number(flags.port || 8789)
      const runtime = await createRuntimeServer({ projectDir: dir, port, log: console.log })
      console.log(`\n运行时：${runtime.url}  ·  POST /message  ·  Ctrl+C 停止`)
      await new Promise((resolveSignal) => {
        const stop = async () => {
          await runtime.close()
          resolveSignal()
        }
        process.once('SIGINT', stop)
        process.once('SIGTERM', stop)
      })
    }
    return report
  })
}

async function commandDev(flags, positionals) {
  const target = positionals[0] || '.'
  const port = Number(flags.port || 8789)
  const host = String(flags.host || '127.0.0.1')
  const project = inspectProject(resolve(target))
  if (!project.ok) throw new Error(project.errors.join('；'))
  const runtime = await createRuntimeServer({ projectDir: project.dir, port, host, log: console.log })
  console.log(`开发运行时：${runtime.url}`)
  console.log(`  GET /health  GET /manifest  POST /message`)
  console.log('  Ctrl+C 停止')
  await new Promise((resolveSignal) => {
    const stop = async () => {
      await runtime.close()
      resolveSignal()
    }
    process.once('SIGINT', stop)
    process.once('SIGTERM', stop)
  })
}

export async function runCli(argv = process.argv.slice(2)) {
  const command = String(argv[0] || '')
  const { flags, positionals } = parseArgs(argv.slice(1))
  if (!command || command === 'help' || flags.help) {
    console.log(HELP)
    return { ok: true }
  }
  if (command === 'version' || flags.version) {
    console.log('botdeck 0.1.0')
    return { ok: true }
  }
  if (command === 'init') return commandInit(flags, positionals)
  if (command === 'dev') return commandDev(flags, positionals)
  if (command === 'check') return commandCheck(flags, positionals)
  if (command === 'package') return commandPackage(flags, positionals)
  if (command === 'run') return commandRun(flags, positionals)
  throw new Error(`未知命令：${command}\n\n${HELP}`)
}
