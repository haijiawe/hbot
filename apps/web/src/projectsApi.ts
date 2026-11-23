/**
 * Rust 项目库的 Tauri 传输层。
 *
 * 这条链路不经过 8787/8788 的 Node 运行层：`projects/<id>/hbot.json` 由 Rust 侧扫描，
 * 进程型项目由 Rust 拉起/停止。浏览器开发页没有 `__TAURI_INTERNALS__` 时明确报“需要
 * 桌面应用”，不退回 mock 数据。
 */

import { invokeRust, rustRpcAvailable } from './rustRpc'
import { noteActiveProject } from './projectContext'

export interface RustProject {
  id: string
  name: string
  path: string
  runtime: 'process' | 'quickjs' | 'unknown'
  language: 'python' | 'node' | 'go' | 'rust' | 'typescript' | 'other' | 'unknown'
  status: 'online' | 'offline'
  pid: number | null
  command: string | null
  platform: string | null
  bots: number
  logPath: string | null
}

export type ProjectKind = 'quickjs' | 'process'
export type ProcessLanguage = 'python' | 'node' | 'go'

export interface CreateProjectInput {
  name: string
  kind: ProjectKind
  language?: ProcessLanguage
}

export function rustProjectLibraryAvailable(): boolean {
  return rustRpcAvailable()
}

export async function fetchRustProjects(): Promise<RustProject[]> {
  return invokeRust<RustProject[]>('botdeck_projects')
}

/**
 * 新建项目。QuickJS 走 Rust 的 `hbot_code::manifest::scaffold`；
 * 进程型生成 `runtime.command` 与对应语言骨架。两边都真实落盘。
 */
export async function createRustProject(input: CreateProjectInput): Promise<RustProject> {
  return invokeRust<RustProject>('botdeck_project_create', { request: input })
}

export async function startRustProject(id: string): Promise<RustProject> {
  const project = await invokeRust<RustProject>('botdeck_project_start', { id })
  // 进程型项目由 ProjectLibrary 直接拉子进程，不会切核心 workspace；QuickJS 会
  // dispatch `project_open`，这里记下来，避免 Bots 页面再开一次把 Bot 停掉。
  if (project.runtime === 'quickjs') noteActiveProject(project.path)
  return project
}

export async function stopRustProject(id: string): Promise<RustProject> {
  return invokeRust<RustProject>('botdeck_project_stop', { id })
}

export async function fetchProjectLog(id: string, lines = 300): Promise<string> {
  return invokeRust<string>('botdeck_project_log', { id, lines })
}
