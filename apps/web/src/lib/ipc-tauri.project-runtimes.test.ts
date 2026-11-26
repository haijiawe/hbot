// @vitest-environment jsdom
/**
 * 项目 runtime 列表 / 停止的桌面壳映射（A 路线 P3）。
 *
 * 这两个命令是**宿主级** Tauri 命令，不属于项目业务 `dispatch`：
 * - `project_runtimes` → `{ projects: ProjectRuntimeInfo[] }`；
 * - `project_stop` → `{ stopped: boolean }`（本来没在跑不算错误）。
 *
 * 形状非法必须抛 `IpcError`，不能把 `undefined` 当成“没有项目”静默吞掉。
 */

import { afterEach, describe, expect, it, vi } from 'vitest'
import { IpcError, listProjectRuntimes, stopProjectRuntime } from './ipc-tauri'

function installFakeHost(handler: (command: string) => unknown) {
  const invoke = vi.fn(async (command: string) => handler(command))
  Object.defineProperty(window, '__TAURI_INTERNALS__', {
    configurable: true,
    writable: true,
    value: { invoke, transformCallback: () => 1 },
  })
  return invoke
}

afterEach(() => {
  delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
})

describe('listProjectRuntimes', () => {
  it('返回每个项目 runtime 的 PID/CPU/内存快照', async () => {
    installFakeHost((command) => {
      if (command !== 'project_runtimes') throw new Error(`未知命令：${command}`)
      return {
        runtimeBin: 'C:/hbot/hbot.exe',
        projects: [
          {
            root: 'C:/work/a',
            pid: 1234,
            addr: '127.0.0.1:5678',
            alive: true,
            last_error: null,
            cpu_percent: 2.5,
            memory_bytes: 104857600,
          },
        ],
      }
    })

    const projects = await listProjectRuntimes()
    expect(projects).toHaveLength(1)
    expect(projects[0]?.pid).toBe(1234)
    expect(projects[0]?.cpu_percent).toBe(2.5)
    expect(projects[0]?.memory_bytes).toBe(104857600)
    expect(projects[0]?.last_error).toBeNull()
  })

  it('degraded 条目原样返回，带退出原因而不是被过滤掉', async () => {
    installFakeHost((command) => {
      if (command !== 'project_runtimes') throw new Error(`未知命令：${command}`)
      return {
        projects: [
          {
            root: 'C:/work/a',
            pid: 99,
            addr: '127.0.0.1:5678',
            alive: false,
            last_error: '项目 runtime 进程已退出（exit status: 101）',
            cpu_percent: 0,
            memory_bytes: 0,
          },
        ],
      }
    })

    const projects = await listProjectRuntimes()
    expect(projects).toHaveLength(1)
    expect(projects[0]?.alive).toBe(false)
    expect(projects[0]?.last_error).toContain('已退出')
  })

  it('projects 不是数组时抛 IpcError，不能当空列表', async () => {
    installFakeHost((command) => {
      if (command !== 'project_runtimes') throw new Error(`未知命令：${command}`)
      return { projects: 'nope' }
    })

    await expect(listProjectRuntimes()).rejects.toBeInstanceOf(IpcError)
  })
})

describe('stopProjectRuntime', () => {
  it('把项目路径原样过 wire，true 表示真的停了一个进程', async () => {
    const invoke = installFakeHost((command) => {
      if (command !== 'project_stop') throw new Error(`未知命令：${command}`)
      return { stopped: true }
    })

    await expect(stopProjectRuntime('C:/work/a')).resolves.toBe(true)
    expect(invoke).toHaveBeenCalledWith('project_stop', { path: 'C:/work/a' })
  })

  it('stopped=false 是幂等结果，不是错误', async () => {
    installFakeHost((command) => {
      if (command !== 'project_stop') throw new Error(`未知命令：${command}`)
      return { stopped: false }
    })

    await expect(stopProjectRuntime('C:/work/a')).resolves.toBe(false)
  })

  it('宿主返回 error 字段时抛出来（UI 要能显示原因）', async () => {
    installFakeHost((command) => {
      if (command !== 'project_stop') throw new Error(`未知命令：${command}`)
      return { stopped: false, error: '项目目录不存在' }
    })

    await expect(stopProjectRuntime('C:/work/a')).rejects.toMatchObject({
      detail: { message: '项目目录不存在' },
    })
  })
})
