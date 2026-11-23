/**
 * BotDeck 原生 Agent 的 Tauri 传输层。
 *
 * 命令走 `dispatch`（Rust `Command` DTO 的唯一入口），事件走 `botdeck_agent_events`
 * 的有界缓冲。这里不连接 8787/8788，也不依赖 Node 运行层。
 */

import { dispatchRust, invokeRust, rustRpcAvailable } from './rustRpc'
import { noteActiveProject } from './projectContext'

export interface NativeToolCall {
  id: string
  sessionId: string
  name: string
  args: unknown
  result?: unknown
  status: string
  approval?: string | null
  createdAt?: number
  finishedAt?: number | null
}

export interface NativeDiffHunk {
  index: number
  oldStart: number
  oldLines: number
  newStart: number
  newLines: number
  lines: string[]
}

export interface NativeEditFile {
  path: string
  hunks: NativeDiffHunk[]
}

export type NativeAgentEvent =
  | { type: 'agent.delta'; sessionId: string; text: string }
  | { type: 'agent.step'; sessionId: string; step: number }
  | { type: 'agent.done'; sessionId: string; error?: string | null }
  | { type: 'agent.tool'; sessionId: string; call: NativeToolCall }
  | { type: 'approval.request'; approvalId: string; tool: string; args: unknown; risk: string }
  | { type: 'agent.diff'; editId: string; files: NativeEditFile[] }

export function nativeAgentAvailable(): boolean {
  return rustRpcAvailable()
}

async function dispatch(command: Record<string, unknown>): Promise<unknown> {
  return dispatchRust(command)
}

/** 打开一个项目，让 Rust Agent 的 workspace 切到它。重复打开同一项目会重置会话，前端需自行去重。 */
export async function openNativeProject(path: string): Promise<string> {
  const data = await dispatch({ type: 'project_open', path })
  if (typeof data === 'object' && data !== null && 'path' in data && typeof data.path === 'string') {
    // Windows canonical path is `\\?\E:\...`; strip the verbatim prefix before showing it.
    const prefix = String.fromCharCode(92, 92, 63, 92)
    const root = data.path.startsWith(prefix) ? data.path.slice(prefix.length) : data.path
    noteActiveProject(root)
    return root
  }
  noteActiveProject(path)
  return path
}

/** 发一条用户消息；新建会话时返回 `sessionId`，后续消息带上同一个 ID。 */
export async function sendNativeAgent(text: string, sessionId: string | null): Promise<string | null> {
  const data = await dispatch({
    type: 'agent_send',
    ...(sessionId ? { sessionId } : {}),
    text,
  })
  if (typeof data === 'object' && data !== null && 'sessionId' in data && typeof data.sessionId === 'string') {
    return data.sessionId
  }
  return sessionId
}

export async function cancelNativeAgent(sessionId: string): Promise<void> {
  await dispatch({ type: 'agent_cancel', sessionId })
}

export async function approveNativeAgent(approvalId: string, approve: boolean, always = false): Promise<void> {
  await dispatch({
    type: 'agent_approve',
    approvalId,
    decision: approve ? 'approve' : 'deny',
    always,
  })
}

export async function applyNativeEdit(editId: string, acceptHunks: number[]): Promise<void> {
  await dispatch({ type: 'edit_apply', editId, acceptHunks })
}

export async function rejectNativeEdit(editId: string): Promise<void> {
  await dispatch({ type: 'edit_reject', editId })
}

/** 取走 Rust 侧缓冲的 Agent 事件；没有事件时返回空数组。 */
export async function drainNativeAgentEvents(): Promise<NativeAgentEvent[]> {
  return invokeRust<NativeAgentEvent[]>('botdeck_agent_events')
}
