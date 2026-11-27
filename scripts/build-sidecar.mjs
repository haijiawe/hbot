#!/usr/bin/env node
// 构建 Tauri 打包所需的项目 runtime sidecar。
//
// `crates/hbot-desktop/binaries/` 被 .gitignore 忽略，CI 干净检出里不会有
// `hbot-<target-triple>`；而 `tauri.conf.json` 的 `bundle.externalBin` 和
// `scripts/check-tauri-conf.mjs` 都要求当前平台的 sidecar 存在。
//
// 这个脚本只做一件事：`cargo build -p hbot-cli --release`，再把产物复制成
// Tauri 要求的 `<target-triple>` 文件名。前端产物、desktop release 构建和
// bundler 都不在它里面，避免和 `scripts/build-desktop.mjs` 的职责重叠。
//
// 用法：node scripts/build-sidecar.mjs

import { spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '..')
const isWindows = process.platform === 'win32'
const targetDir = process.env.CARGO_TARGET_DIR || join(repoRoot, 'target')

function targetTriple() {
  if (process.env.TAURI_ENV_TARGET_TRIPLE) return process.env.TAURI_ENV_TARGET_TRIPLE
  const arch = process.arch === 'arm64' ? 'aarch64' : 'x86_64'
  if (process.platform === 'win32') return `${arch}-pc-windows-msvc`
  if (process.platform === 'darwin') return `${arch}-apple-darwin`
  return `${arch}-unknown-linux-gnu`
}

const triple = targetTriple()
const exeSuffix = isWindows ? '.exe' : ''
const cliPath = join(targetDir, 'release', `hbot${exeSuffix}`)
const sidecarDir = join(repoRoot, 'crates', 'hbot-desktop', 'binaries')
const sidecarPath = join(sidecarDir, `hbot-${triple}${exeSuffix}`)

console.log(`==> 构建 hbot-cli（release，target=${triple}）`)
const cargo = spawnSync('cargo', ['build', '-p', 'hbot-cli', '--release'], {
  cwd: repoRoot,
  stdio: 'inherit',
  shell: isWindows,
})
if (cargo.error) {
  console.error(`启动 cargo 失败: ${cargo.error.message}`)
  process.exit(1)
}
if (cargo.status !== 0) {
  console.error(`cargo build 失败，退出码 ${cargo.status}`)
  process.exit(cargo.status ?? 1)
}
if (!existsSync(cliPath)) {
  console.error(`构建完成但找不到 CLI 产物: ${cliPath}`)
  process.exit(1)
}

mkdirSync(sidecarDir, { recursive: true })
copyFileSync(cliPath, sidecarPath)
console.log(`==> sidecar 已写入: ${sidecarPath}`)
