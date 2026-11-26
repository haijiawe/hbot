#!/usr/bin/env node
// 桌面端打包前置流水线：前端产物 → 配置校验 → release 二进制 → （可选）真跑 bundler。
//
// 默认**不**跑 bundler（`cargo tauri build` 会下载 WiX / NSIS / AppImage 工具链，
// 首次还要联网），只做到「二进制可产出、配置可解析」；真打包必须显式 --bundle。
//
// 用法：
//   node scripts/build-desktop.mjs                  # 前端 + 校验 + release 构建
//   node scripts/build-desktop.mjs --skip-web       # 复用已有 apps/web/dist
//   node scripts/build-desktop.mjs --target-dir D:\hbot-target\pkg
//   node scripts/build-desktop.mjs --bundle         # 额外真跑 tauri bundler（cargo-tauri 或 npx）
//
// 退出码：0 = 成功；1 = 某一步失败（原样透传子进程退出码）。

import { spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '..')
const webDir = join(repoRoot, 'apps', 'web')
const distDir = join(webDir, 'dist')
const isWindows = process.platform === 'win32'

const argv = process.argv.slice(2)
const flags = {
  skipWeb: argv.includes('--skip-web'),
  bundle: argv.includes('--bundle'),
}
const targetDirArg = valueOf('--target-dir')
const targetDir = targetDirArg ? resolve(targetDirArg) : (process.env.CARGO_TARGET_DIR || join(repoRoot, 'target'))

function targetTriple() {
  if (process.env.TAURI_ENV_TARGET_TRIPLE) return process.env.TAURI_ENV_TARGET_TRIPLE
  const arch = process.arch === 'arm64' ? 'aarch64' : 'x86_64'
  if (process.platform === 'win32') return `${arch}-pc-windows-msvc`
  if (process.platform === 'darwin') return `${arch}-apple-darwin`
  return `${arch}-unknown-linux-gnu`
}

function valueOf(name) {
  const i = argv.indexOf(name)
  return i >= 0 && argv[i + 1] && !argv[i + 1].startsWith('--') ? argv[i + 1] : undefined
}

function step(title) {
  console.log(`\n=== ${title} ===`)
}

function run(cmd, args, opts = {}) {
  // Windows 下 `shell: true` 时 Node 不做 argv 引号处理；带空格的 exe（例如
  // 沙箱里的 node.exe）必须自己加引号，否则 cmd.exe 会在空格处截断。
  const executable = isWindows && /\s/.test(cmd) ? `"${cmd}"` : cmd
  console.log(`$ ${executable} ${args.join(' ')}`)
  // stdio: inherit —— 受限沙箱下孙进程拿不到管道 stdio，继承最稳，也保留原生颜色/进度
  const res = spawnSync(executable, args, {
    cwd: opts.cwd ?? repoRoot,
    stdio: 'inherit',
    env: { ...process.env, ...(opts.env ?? {}) },
    shell: isWindows, // Windows 上 pnpm / cargo 都是 .cmd / .exe 包装
  })
  if (res.error) {
    console.error(`启动失败: ${res.error.message}`)
    process.exit(1)
  }
  if (res.status !== 0) {
    console.error(`失败: ${executable} ${args.join(' ')} 退出码 ${res.status}`)
    process.exit(res.status ?? 1)
  }
}

// 1) 前端产物：Tauri 把 frontendDist 整个目录内嵌进二进制，缺了就打包失败
step('前端产物 (apps/web/dist)')
if (flags.skipWeb) {
  console.log('跳过（--skip-web）')
} else {
  const hasPnpm = spawnSync(isWindows ? 'pnpm.cmd' : 'pnpm', ['--version'], { stdio: 'ignore' }).status === 0
  if (hasPnpm) {
    run('pnpm', ['--dir', 'apps/web', 'run', 'build'])
  } else {
    console.log('未找到 pnpm，回退 npm')
    run('npm', ['--prefix', 'apps/web', 'run', 'build'])
  }
}
if (!existsSync(join(distDir, 'index.html'))) {
  console.error(`缺少 ${distDir}\\index.html —— 打包会让窗口白屏/失败，先跑 pnpm --dir apps/web build`)
  process.exit(1)
}
console.log(`dist 就绪: ${distDir}`)

// 2) 项目 runtime sidecar：A 路线下桌面壳会拉起 `hbot serve --project`，
//    安装包里必须有同一个 CLI。Tauri externalBin 要求文件名带 target triple。
const triple = targetTriple()
const sidecarDir = join(repoRoot, 'crates', 'hbot-desktop', 'binaries')
const sidecarName = `hbot-${triple}${isWindows ? '.exe' : ''}`
step(`项目 runtime sidecar (${sidecarName})`)
run('cargo', ['build', '-p', 'hbot-cli', '--release'], { env: { CARGO_TARGET_DIR: targetDir } })
const cliPath = join(targetDir, 'release', isWindows ? 'hbot.exe' : 'hbot')
if (!existsSync(cliPath)) {
  console.error(`构建完成但找不到 CLI 产物: ${cliPath}`)
  process.exit(1)
}
mkdirSync(sidecarDir, { recursive: true })
const sidecarPath = join(sidecarDir, sidecarName)
copyFileSync(cliPath, sidecarPath)
console.log(`sidecar: ${sidecarPath}`)

// 3) 配置校验（纯本地、零依赖，替代 bundler 的解析步骤）
step('配置校验 (scripts/check-tauri-conf.mjs)')
run(process.execPath, [join(repoRoot, 'scripts', 'check-tauri-conf.mjs')])

// 4) release 二进制（build.rs 里的 tauri_build::build() 会用 serde 解析 tauri.conf.json）
step('release 构建')
if (process.env.CARGO_TARGET_DIR !== targetDir) {
  console.log(`CARGO_TARGET_DIR=${targetDir}`)
}
run('cargo', ['build', '-p', 'hbot-desktop', '--release'], {
  env: { CARGO_TARGET_DIR: targetDir },
})

const exePath = join(targetDir, 'release', isWindows ? 'hbot-desktop.exe' : 'hbot-desktop')
if (!existsSync(exePath)) {
  console.error(`构建完成但找不到产物: ${exePath}`)
  process.exit(1)
}
const bytes = statSync(exePath).size
console.log(`产物: ${exePath}`)
console.log(`体积: ${(bytes / 1024 / 1024).toFixed(2)} MiB (${bytes} 字节)`)

// 5) 可选：真跑 bundler
if (!flags.bundle) {
  console.log('\n未跑 bundler（默认行为）。真出安装包见 docs/spikes/S5-packaging.md：')
  console.log('  npx -y @tauri-apps/cli@2 build --bundles nsis   # Windows（本机没装 cargo-tauri 时）')
  console.log('  cargo tauri build --bundles nsis               # 已装 cargo-tauri')
  console.log('  cargo tauri build --bundles deb,appimage    # Linux（需 libwebkit2gtk-4.1-dev 等系统依赖）')
  console.log('  cargo tauri build --bundles dmg             # macOS（需 Xcode CLT + .icns 图标）')
  console.log('加 --bundle 才会真跑（会下载工具链）。')
  process.exit(0)
}

const desktopDir = join(repoRoot, 'crates', 'hbot-desktop')
const hasCargoTauri =
  spawnSync('cargo', ['tauri', '--version'], { stdio: 'ignore', shell: isWindows }).status === 0
step(hasCargoTauri ? 'bundler (cargo tauri build --bundles nsis)' : 'bundler (npx tauri build --bundles nsis)')
// Tauri 项目根是 `crates/hbot-desktop`（tauri.conf.json 与 Cargo.toml 同目录），
// 不能在仓库根跑：CLI 会找不到 `tauri.conf.json`。只出 NSIS：本机没有 WiX，配置里的
// `msi` target 会直接失败；NSIS 安装器才是当前 Windows 交付物。
//
// 本机没有 `cargo-tauri`，但 npx 能拿到官方 CLI。两条路径跑的是同一个 bundler，
// 有 cargo-tauri 时优先用它（离线、版本和 cargo 锁一致），否则回退 npx。
if (hasCargoTauri) {
  run('cargo', ['tauri', 'build', '--bundles', 'nsis'], {
    cwd: desktopDir,
    env: { CARGO_TARGET_DIR: targetDir },
  })
} else {
  run('npx', ['-y', '@tauri-apps/cli@2', 'build', '--bundles', 'nsis'], {
    cwd: desktopDir,
    env: { CARGO_TARGET_DIR: targetDir },
  })
}
console.log('\nbundler 完成，产物在 target/release/bundle/ 下。')