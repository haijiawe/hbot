import type { BotStatus, LogEntry } from './types'

export const BOT_STATUS_TEXT: Record<BotStatus, string> = {
  online: '在线',
  degraded: '抖动',
  offline: '离线',
  starting: '启动中',
  stopping: '停止中',
}

export const LOG_LEVEL_TEXT: Record<LogEntry['level'], string> = {
  info: '信息',
  warn: '告警',
  error: '错误',
  debug: '调试',
}

export const LOG_LEVELS = ['all', 'info', 'warn', 'error', 'debug'] as const
