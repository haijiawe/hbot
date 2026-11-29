/**
 * BotDeck 页面共用的“真实数据”投影。
 *
 * 只做读取与格式化：不造假字段、不补演示值。后端没给的（延迟 / CPU / 消息数）
 * 在页面上必须显示 `—` 或“未接入”，不能从别的地方借一个数字来填空。
 */

import type { FileNode } from './ipc'

export interface FlatFile {
  name: string
  path: string
  depth: number
}

/** 项目文件树里的文件总数（不含目录）。 */
export function countFiles(nodes: FileNode[]): number {
  let total = 0
  for (const node of nodes) {
    if (node.kind === 'file') total += 1
    if (node.children) total += countFiles(node.children)
  }
  return total
}

/** 文件树拍平成“路径 + 深度”，给工坊工程面/代码导航用。 */
export function flattenFiles(nodes: FileNode[], depth = 0): FlatFile[] {
  const rows: FlatFile[] = []
  for (const node of nodes) {
    if (node.kind === 'file') {
      rows.push({ name: node.name, path: node.path, depth })
    }
    if (node.children) rows.push(...flattenFiles(node.children, depth + 1))
  }
  return rows
}

/** 项目显示名：优先用 `rootName`，否则从路径取最后一段。 */
export function projectName(rootName: string, projectRoot: string | null): string {
  if (rootName.trim().length > 0) return rootName
  if (projectRoot === null) return '未打开项目'
  const parts = projectRoot.replace(/[\\/]+$/, '').split(/[\\/]/)
  return parts[parts.length - 1] ?? projectRoot
}

/** 给用户看的项目路径：去掉 Windows 规范化前缀 `\\?\`，内部身份仍用原路径。 */
export function projectPath(projectRoot: string): string {
  return projectRoot.replace(/^\\\\\?\\/, '')
}

/** 更新时间的短格式；解析失败就原样返回，不假装成“刚刚”。 */
export function formatTime(value: string | number): string {
  if (typeof value === 'number' && value <= 0) return '—'
  const parsed = typeof value === 'number' ? value : Date.parse(value)
  if (!Number.isFinite(parsed)) return String(value)
  const now = Date.now()
  const diff = now - parsed
  if (diff >= 0 && diff < 60_000) return '刚刚'
  if (diff >= 0 && diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`
  if (diff >= 0 && diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`
  return new Date(parsed).toLocaleDateString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
  })
}

/** 运行日志里的本地时间 HH:mm:ss。 */
export function formatClock(epoch: number): string {
  const date = new Date(epoch)
  if (!Number.isFinite(date.getTime())) return '—'
  return date.toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  })
}

/** 运行时长（秒 → 人读）；`null` 或非法值一律 `—`，不拿 0 冒充“刚启动”。 */
export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return '—'
  if (!Number.isFinite(seconds) || seconds < 0) return '—'
  const total = Math.floor(seconds)
  if (total < 60) return `${total} 秒`
  const minutes = Math.floor(total / 60)
  if (minutes < 60) return `${minutes} 分`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} 时 ${minutes % 60} 分`
  return `${Math.floor(hours / 24)} 天 ${hours % 24} 时`
}

/** 平台标识 → 人类可读名字；未知平台原样显示，不猜。 */
export const PLATFORM_LABEL: Readonly<Record<string, string>> = {
  local: '本地',
  onebot: 'OneBot',
  onebot11: 'OneBot 11',
  qq: 'QQ',
  'qq-official': 'QQ 官方',
  qq_official: 'QQ 官方',
  generic: '通用',
  webhook: '通用 Webhook',
  telegram: 'Telegram',
  feishu: '飞书',
  wecom: '企业微信',
  dingtalk: '钉钉',
  discord: 'Discord',
}

export function platformLabel(platform: string): string {
  return PLATFORM_LABEL[platform] ?? platform
}

/** 状态点的类名与 `lib/bot-action.ts` 同源；只给卡片的圆点用。 */
export function statusTone(status: string): 'ok' | 'warn' | 'danger' | 'idle' {
  if (status === 'running') return 'ok'
  if (status === 'degraded' || status === 'starting' || status === 'stopping') return 'warn'
  if (status === 'stopped') return 'idle'
  return 'danger'
}
