/** 展示层格式化；纯函数，便于单测与复用。 */

import type { LogLevel } from './ipc'

/**
 * 毫秒时间戳 → 本地 `HH:MM:SS`（时分秒两位补零，只给钟点不给日期）。
 *
 * `0` 与非有限值给空串：契约里它们表示"没有这个时间"（`WaitView.deadline: 0`、
 * `JobView.createdAt: 0` 都是未设置的哨兵），渲染成 `00:00:00` 会被读成"1970 年零点"。
 * 作业看板原先抄了一份带这个 guard 的 `clockOf`（`lib/job-board.ts`，已删）：两份实现
 * 漂移过一次（一个给空串、一个给 1970），现在这里是唯一实现，改行为只改这里。
 */
export function formatClock(at: number): string {
  if (!Number.isFinite(at) || at <= 0) return ''
  const date = new Date(at)
  const hours = String(date.getHours()).padStart(2, '0')
  const minutes = String(date.getMinutes()).padStart(2, '0')
  const seconds = String(date.getSeconds()).padStart(2, '0')
  return `${hours}:${minutes}:${seconds}`
}

export function formatCount(value: number): string {
  return value.toLocaleString('zh-CN')
}

/** 日志级别标签：颜色之外必须有文字，避免只靠颜色表达状态（a11y §11）。 */
export function logLevelLabel(level: LogLevel): string {
  switch (level) {
    case 'debug':
      return 'DEBUG'
    case 'info':
      return 'INFO'
    case 'warn':
      return 'WARN'
    case 'error':
      return 'ERROR'
    default: {
      const exhaustive: never = level
      return String(exhaustive)
    }
  }
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message
  return String(error)
}