// @vitest-environment jsdom
/**
 * Agent 会话历史三条命令的桌面壳映射（`lib/ipc-tauri.ts`）。
 *
 * 背景：2026-11-27 真实 Tauri 验收发现 `agent_sessions` / `agent_session_load` /
 * `agent_session_delete` 只在 `ipc-mock` 里接了，桌面端 `dispatchViaTauri` 没有分支、
 * 返回 `undefined`。面板于是把“核心明明有会话”显示成“当前会话（未落盘）”，
 * 删除也只是本地移除、文件还在。这里钉死 wire 形状，防止再漏。
 */

import { afterEach, describe, expect, it, vi } from 'vitest'
import { IpcError, dispatchViaTauri } from './ipc-tauri'

function installFakeCore(response: unknown) {
  const invoke = vi.fn(async (command: string) => {
    if (command !== 'dispatch') throw new Error(`未知命令：${command}`)
    return response
  })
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

describe('dispatchViaTauri：Agent 会话历史', () => {
  it('agent_sessions 落到 agent_sessions，并把空数组当合法结果', async () => {
    const invoke = installFakeCore({ type: 'ok', data: [] })

    await expect(dispatchViaTauri({ type: 'agent_sessions' })).resolves.toEqual([])
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: { type: 'agent_sessions' },
    })
  })

  it('agent_session_load 带 sessionId 落到 agent_session_load', async () => {
    const view = {
      sessionId: 'session-old',
      title: '旧会话',
      updatedAt: 1,
      messages: [{ role: 'user', text: '旧消息', at: 1 }],
      tools: [],
    }
    const invoke = installFakeCore({ type: 'ok', data: view })

    await expect(
      dispatchViaTauri({ type: 'agent_session_load', sessionId: 'session-old' }),
    ).resolves.toEqual(view)
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: { type: 'agent_session_load', sessionId: 'session-old' },
    })
  })

  it('agent_session_delete 是幂等 void 命令：data: null 也算成功', async () => {
    const invoke = installFakeCore({ type: 'ok', data: null })

    await expect(
      dispatchViaTauri({ type: 'agent_session_delete', sessionId: 'session-old' }),
    ).resolves.toBeNull()
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: { type: 'agent_session_delete', sessionId: 'session-old' },
    })
  })

  it('agent_sessions_page 把游标与 limit 原样带过去，缺省 limit 落 null', async () => {
    const page = [{ sessionId: 'session-2', title: '更旧', updatedAt: 2, messageCount: 1, busy: false }]
    const invoke = installFakeCore({ type: 'ok', data: page })

    await expect(
      dispatchViaTauri({
        type: 'agent_sessions_page',
        cursor: { updatedAt: 1, sessionId: 'session-1' },
        limit: 50,
      }),
    ).resolves.toEqual(page)
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: {
        type: 'agent_sessions_page',
        cursor: { updatedAt: 1, sessionId: 'session-1' },
        limit: 50,
      },
    })

    invoke.mockClear()
    await dispatchViaTauri({ type: 'agent_sessions_page' })
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: { type: 'agent_sessions_page', cursor: null, limit: null },
    })
  })

  it('agent_sessions_prune 缺省字段落 null，核心按 dryRun 默认 true 预演', async () => {
    const result = { dryRun: true, candidates: 0, removed: [], skippedBusy: 0 }
    const invoke = installFakeCore({ type: 'ok', data: result })

    await expect(dispatchViaTauri({ type: 'agent_sessions_prune' })).resolves.toEqual(result)
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: {
        type: 'agent_sessions_prune',
        maxCount: null,
        maxAgeDays: null,
        dryRun: null,
      },
    })
  })

  it('核心回 -32001 时把错误码带出来', async () => {
    installFakeCore({
      type: 'error',
      error: { code: -32001, message: 'agent_session_load: 会话不存在', data: null },
    })

    await expect(
      dispatchViaTauri({ type: 'agent_session_load', sessionId: 'missing' }),
    ).rejects.toThrow(IpcError)
    await expect(
      dispatchViaTauri({ type: 'agent_session_load', sessionId: 'missing' }),
    ).rejects.toThrow('-32001')
  })
})

describe('dispatchViaTauri：工坊总览与本地发布（同一批漏接的命令）', () => {
  it('studio_project 走 callWire 返回聚合视图', async () => {
    installFakeCore({ type: 'ok', data: { project: 'demo' } })

    await expect(dispatchViaTauri({ type: 'studio_project' })).resolves.toEqual({ project: 'demo' })
  })

  it('release_list 空数组是合法结果', async () => {
    installFakeCore({ type: 'ok', data: [] })

    await expect(dispatchViaTauri({ type: 'release_list' })).resolves.toEqual([])
  })

  it('release_publish / release_rollback 返回 ReleaseView，回滚带上版本号', async () => {
    const release = {
      version: 'v1',
      publishedAt: 1,
      artifactHash: 'abc',
      files: 1,
    }
    const invoke = installFakeCore({ type: 'ok', data: release })

    await expect(dispatchViaTauri({ type: 'release_publish' })).resolves.toEqual(release)
    await expect(
      dispatchViaTauri({ type: 'release_rollback', version: 'v1' }),
    ).resolves.toEqual(release)
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: { type: 'release_rollback', version: 'v1' },
    })
  })
})
