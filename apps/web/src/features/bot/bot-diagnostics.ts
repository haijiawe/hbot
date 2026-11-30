/**
 * 启动页“复制诊断”的纯文本组装；只在用户点击时懒加载，避免把这段文案算进首屏。
 *
 * 不包含密钥正文：`key` 只传“已配置/未配置 + 存储位置”的摘要。
 */

import { formatDuration, formatTime, platformLabel, projectPath } from '../../lib/project-facts'
import type { BotRuntimeView } from '../../lib/ipc'

export interface BotDiagnosticInput {
  projectRoot: string | null
  botName: string
  botId: string
  status: string
  platform: string
  adapterLabel: string
  adapterDetail: string
  model: string
  endpoint: string
  key: string
  runtime: BotRuntimeView | undefined
  lastError: string | null
  profileError: string | null
}

export async function copyBotDiagnostics(input: BotDiagnosticInput): Promise<string> {
  const lastError = input.runtime?.lastError ?? input.lastError
  const events = input.runtime?.recentEvents ?? []
  const text = [
    'HBot 诊断',
    `时间：${new Date().toISOString()}`,
    `项目：${input.projectRoot === null ? '未打开' : projectPath(input.projectRoot)}`,
    `Bot：${input.botName}（${input.botId}）`,
    `状态：${input.status}`,
    `平台：${platformLabel(input.platform)} · ${input.adapterLabel} · ${input.adapterDetail}`,
    `模型：${input.model} · ${input.endpoint}`,
    `密钥：${input.key}`,
    `运行：${
      input.runtime
        ? `${formatDuration(input.runtime.uptimeSec)} · 队列 ${input.runtime.queueDepth ?? '—'} · 连续失败 ${input.runtime.consecutiveFailures ?? '—'}`
        : '未运行'
    }`,
    `最近错误：${lastError ?? '无'}`,
    `配置读取：${input.profileError ?? '正常'}`,
    '最近运行事件：',
    ...(events.length > 0
      ? events.slice(0, 8).map((event) => `- ${formatTime(event.at)} ${event.kind}：${event.message}`)
      : ['- 无（本次宿主进程里还没有运行事件）']),
  ]
  await navigator.clipboard.writeText(text.join('\n'))
  return '诊断信息已复制；不含密钥正文。'
}
