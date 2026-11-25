/**
 * 最近项目列表（`lib/recent-projects.ts`）。
 *
 * 这里不测 UI：只钉“路径身份、同路径去重、上限、坏存档降级”四个判据。
 * 真实打开动作仍由 `project-actions.test.ts` 覆盖；列表只是快捷入口，不能替代门闩。
 */

import { beforeEach, describe, expect, it } from 'vitest'
import {
  RECENT_PROJECTS_LIMIT,
  RECENT_PROJECTS_STORAGE_KEY,
  clearRecentProjects,
  projectFolderName,
  readRecentProjects,
  rememberRecentProject,
  type RecentProject,
} from './recent-projects'

/** localStorage 的替身：只实现本文件用到的两个方法，能按需抛错。 */
function memoryStorage() {
  const values = new Map<string, string>()
  return {
    values,
    getItem(key: string): string | null {
      return values.get(key) ?? null
    },
    setItem(key: string, value: string): void {
      values.set(key, value)
    },
  }
}

let storage: ReturnType<typeof memoryStorage>

beforeEach(() => {
  storage = memoryStorage()
})

describe('projectFolderName', () => {
  it('取 Windows / POSIX 路径的最后一段，并去掉尾部分隔符', () => {
    expect(projectFolderName('C:\\work\\demo')).toBe('demo')
    expect(projectFolderName('/home/me/bot/')).toBe('bot')
  })

  it('去掉核心的 Windows 规范化前缀，只显示用户能读的路径名', () => {
    expect(projectFolderName('\\\\?\\E:\\GitHub\\项目\\chat')).toBe('chat')
  })
})

describe('recent projects', () => {
  it('没有存档时返回空数组，不假装有一个默认项目', () => {
    expect(readRecentProjects(storage)).toEqual([])
  })

  it('记住项目：新记录排最前，同路径更新名字而不重复', () => {
    rememberRecentProject('C:\\work\\a', '项目 A', 10, storage)
    rememberRecentProject('C:\\work\\b', undefined, 20, storage)
    const after = rememberRecentProject('C:\\work\\a', '项目 A（改名）', 30, storage)

    expect(after.map((item) => item.path)).toEqual(['C:\\work\\a', 'C:\\work\\b'])
    expect(after[0]?.name).toBe('项目 A（改名）')
    expect(after).toHaveLength(2)
  })

  it('超过上限只保留最近几条，且按时间倒序读回', () => {
    for (let index = 0; index < RECENT_PROJECTS_LIMIT + 2; index += 1) {
      rememberRecentProject(`C:/work/p${index}`, `p${index}`, index, storage)
    }

    const list = readRecentProjects(storage)
    expect(list).toHaveLength(RECENT_PROJECTS_LIMIT)
    expect(list[0]?.path).toBe(`C:/work/p${RECENT_PROJECTS_LIMIT + 1}`)
    expect(list.at(-1)?.path).toBe('C:/work/p2')
  })

  it('坏 JSON / 非数组 / 缺字段的条目被丢弃，不拖垮启动台', () => {
    storage.setItem(RECENT_PROJECTS_STORAGE_KEY, '{not json')
    expect(readRecentProjects(storage)).toEqual([])

    storage.setItem(RECENT_PROJECTS_STORAGE_KEY, JSON.stringify([{ path: 1 }, null]))
    expect(readRecentProjects(storage)).toEqual([])

    const valid: RecentProject = { path: 'C:/ok', name: 'ok', at: 1 }
    storage.setItem(RECENT_PROJECTS_STORAGE_KEY, JSON.stringify([valid, { path: '' }]))
    expect(readRecentProjects(storage)).toEqual([valid])
  })

  it('写入失败不抛，也不让列表落空（只是这次没存下）', () => {
    const failing = {
      getItem: storage.getItem.bind(storage),
      setItem: () => {
        throw new Error('quota 超限')
      },
    }
    expect(() => rememberRecentProject('C:/work/demo', 'demo', 1, failing)).not.toThrow()
    expect(readRecentProjects(failing)).toEqual([])
  })

  it('清空只清自己的 key，不动别的本地数据', () => {
    storage.setItem('hbot.theme', 'dark')
    rememberRecentProject('C:/work/demo', 'demo', 1, storage)
    clearRecentProjects(storage)
    expect(readRecentProjects(storage)).toEqual([])
    expect(storage.getItem('hbot.theme')).toBe('dark')
  })
})
