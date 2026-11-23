/**
 * Bot 运行面的 Rust IPC 传输层。
 *
 * 项目必须先在 Rust 侧 `project_open`；`bot_list` / `bot_conversations` / `bot_jobs`
 * 都是“当前项目”的只读快照，没有第二个 HTTP 后端。
 */

import type {
  BotSummary,
  ConversationSummary,
  JobView,
  ProjectOpenResult,
  RunLog,
  WaitView,
} from './generated'
import { dispatchRust, dispatchRustData } from './rustRpc'
import { displayProjectPath, noteActiveProject } from './projectContext'

function ensureArray<T>(value: unknown, label: string): T[] {
  if (!Array.isArray(value)) throw new Error(`${label} 返回的不是数组`)
  return value as T[]
}

/** 打开（或切换）项目；调用前由页面判断是否真的需要切。 */
export async function openBotsProject(path: string): Promise<string> {
  const data = await dispatchRustData<ProjectOpenResult>({ type: 'project_open', path })
  const root = displayProjectPath(data.path)
  noteActiveProject(root)
  return root
}

export async function fetchBots(): Promise<BotSummary[]> {
  return ensureArray<BotSummary>(await dispatchRust({ type: 'bot_list' }), 'bot_list')
}

export async function fetchBotConversations(botId: string): Promise<ConversationSummary[]> {
  return ensureArray<ConversationSummary>(
    await dispatchRust({ type: 'bot_conversations', botId }),
    'bot_conversations',
  )
}

export async function fetchBotJobs(botId: string, limit = 20): Promise<JobView[]> {
  return ensureArray<JobView>(await dispatchRust({ type: 'bot_jobs', botId, limit }), 'bot_jobs')
}

export async function fetchBotWaits(botId: string, limit = 20): Promise<WaitView[]> {
  return ensureArray<WaitView>(await dispatchRust({ type: 'bot_waits', botId, limit }), 'bot_waits')
}

export async function fetchBotLogs(botId: string, limit = 120): Promise<RunLog[]> {
  return ensureArray<RunLog>(await dispatchRust({ type: 'logs_tail', botId, limit }), 'logs_tail')
}

export async function startBot(botId: string): Promise<void> {
  await dispatchRust({ type: 'bot_start', botId })
}

export async function stopBot(botId: string): Promise<void> {
  await dispatchRust({ type: 'bot_stop', botId })
}

export async function injectBotMessage(botId: string, conversationId: string, text: string): Promise<void> {
  await dispatchRust({ type: 'bot_inject', botId, conversationId, text })
}
