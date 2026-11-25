/**
 * 项目数据投影的纯函数（`lib/project-facts.ts`）。
 *
 * 这些函数被启动台、工坊项目页、代码面包屑共用；只测“真实字段怎么变显示字符串”，
 * 不 mock store，也不假装后端有 PID / 延迟。
 */

import { afterEach, describe, expect, it, vi } from 'vitest'
import type { FileNode } from './ipc'
import {
  countFiles,
  flattenFiles,
  formatClock,
  formatDuration,
  formatTime,
  platformLabel,
  projectName,
  projectPath,
  statusTone,
} from './project-facts'

const TREE: FileNode[] = [
  {
    name: 'src',
    path: 'src',
    kind: 'dir',
    children: [
      { name: 'main.ts', path: 'src/main.ts', kind: 'file' },
      {
        name: 'lib',
        path: 'src/lib',
        kind: 'dir',
        children: [{ name: 'util.ts', path: 'src/lib/util.ts', kind: 'file' }],
      },
    ],
  },
  { name: 'hbot.json', path: 'hbot.json', kind: 'file' },
]

afterEach(() => {
  vi.restoreAllMocks()
})

describe('project facts', () => {
  it('文件树计数只算文件，拍平后保留目录深度', () => {
    expect(countFiles(TREE)).toBe(3)
    expect(flattenFiles(TREE)).toEqual([
      { name: 'main.ts', path: 'src/main.ts', depth: 1 },
      { name: 'util.ts', path: 'src/lib/util.ts', depth: 2 },
      { name: 'hbot.json', path: 'hbot.json', depth: 0 },
    ])
  })

  it('项目名优先用清单名，否则取路径最后一段；没有项目时明确说未打开', () => {
    expect(projectName('聊天示例', 'C:/work/chat')).toBe('聊天示例')
    expect(projectName('', 'C:\\work\\chat\\')).toBe('chat')
    expect(projectName('', null)).toBe('未打开项目')
  })

  it('路径显示去掉 Windows 的 \\\\?\\ 规范化前缀，但不动其他路径', () => {
    expect(projectPath('\\\\?\\E:\\GitHub\\项目\\chat')).toBe('E:\\GitHub\\项目\\chat')
    expect(projectPath('C:\\work\\chat')).toBe('C:\\work\\chat')
    expect(projectPath('mock://project')).toBe('mock://project')
  })

  it('时间格式：0 / 非法值不伪装成刚刚，正常时间给相对描述', () => {
    expect(formatTime(0)).toBe('—')
    expect(formatTime('not-a-date')).toBe('not-a-date')
    vi.spyOn(Date, 'now').mockReturnValue(10_000_000)
    expect(formatTime(9_999_999)).toBe('刚刚')
    expect(formatTime(10_000_000 - 3_600_000)).toBe('1 小时前')
  })

  it('运行时长：null / 非法值显示 —，0 秒是真实值', () => {
    expect(formatDuration(null)).toBe('—')
    expect(formatDuration(Number.NaN)).toBe('—')
    expect(formatDuration(0)).toBe('0 秒')
    expect(formatDuration(59)).toBe('59 秒')
    expect(formatDuration(90)).toBe('1 分')
    expect(formatDuration(3_600 + 120)).toBe('1 时 2 分')
    expect(formatDuration(86_400 + 3_600)).toBe('1 天 1 时')
  })

  it('日志时钟与平台标签：未知平台原样显示，不猜', () => {
    expect(formatClock(0)).toMatch(/08:00:00|00:00:00/) // UTC / UTC+8 两种测试时区都可接受
    expect(platformLabel('local')).toBe('本地')
    expect(platformLabel('made-up')).toBe('made-up')
    expect(statusTone('running')).toBe('ok')
    expect(statusTone('degraded')).toBe('warn')
    expect(statusTone('stopped')).toBe('idle')
  })
})
