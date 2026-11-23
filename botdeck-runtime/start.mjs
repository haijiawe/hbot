#!/usr/bin/env node
/**
 * BotDeck 运行层启动器。
 *
 * 同时拉起两个本地服务：
 * - runtime/supervisor.mjs  → 127.0.0.1:8787（Bot 进程管理 + Agent + 巡检）
 * - server/studio-api.mjs   → 127.0.0.1:8788（Bot 工坊项目 / Agent 账本）
 *
 * 端口已被占用时跳过对应服务，避免重复启动互相踢端口。
 */
import { spawn } from 'node:child_process'
import { connect } from 'node:net'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const HERE = dirname(fileURLToPath(import.meta.url))
const NODE = process.execPath

const services = [
  { name: 'runtime', port: 8787, script: join(HERE, 'runtime', 'supervisor.mjs') },
  { name: 'studio', port: 8788, script: join(HERE, 'server', 'studio-api.mjs') },
]

const isOpen = (port) =>
  new Promise((resolve) => {
    const socket = connect({ host: '127.0.0.1', port })
    const done = (value) => {
      socket.destroy()
      resolve(value)
    }
    socket.setTimeout(700, () => done(false))
    socket.once('connect', () => done(true))
    socket.once('error', () => done(false))
  })

const children = []
const stop = () => {
  for (const child of children) {
    if (!child.killed) child.kill('SIGTERM')
  }
}
process.on('SIGINT', stop)
process.on('SIGTERM', stop)
process.on('exit', stop)

for (const service of services) {
  if (await isOpen(service.port)) {
    console.log(`[botdeck-runtime] ${service.name} 已在 127.0.0.1:${service.port} 运行，跳过`)
    continue
  }
  console.log(`[botdeck-runtime] 启动 ${service.name} → 127.0.0.1:${service.port}`)
  const child = spawn(NODE, [service.script], {
    cwd: service.name === 'runtime' ? join(HERE, 'runtime') : join(HERE, 'server'),
    env: { ...process.env, BOTDECK_EXTERNAL_SERVICES: '1' },
    stdio: 'inherit',
    windowsHide: true,
  })
  children.push(child)
  child.on('exit', (code, signal) => {
    console.log(`[botdeck-runtime] ${service.name} 退出 code=${code} signal=${signal ?? ''}`)
    stop()
  })
}
