// @vitest-environment jsdom
/**
 * 命令注册表与通用 Tauri 转发的协议钉子。
 *
 * 这里不重测业务 handler，只钉两件事：
 * 1. registry 覆盖全部 72 条 UI 命令，`custom` / `void` 名单没有悄悄漂移；
 * 2. 通用转发真的把字段送到对应 wire 命令，且 `void` 命令的 `data: null`
 *    不再被当成"没有返回数据"的错误（`plugin_uninstall`、`inspection_alert_set`
 *    过去就是这条假失败）。
 */

import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  ALL_WIRE_COMMANDS_COVERED,
  COMMAND_INPUTS_MATCH_WIRE,
  COMMAND_OUTPUTS_MATCH_WIRE,
  COMMAND_SPECS,
  UNUSED_WIRE_COMMANDS,
} from './command-registry'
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

describe('COMMAND_SPECS', () => {
  it('覆盖 72 条命令，生成物里的未使用 wire 命令只有 4 条', () => {
    expect(ALL_WIRE_COMMANDS_COVERED).toBe(true)
    expect(COMMAND_INPUTS_MATCH_WIRE).toBe(true)
    expect(COMMAND_OUTPUTS_MATCH_WIRE).toBe(true)
    expect(Object.keys(COMMAND_SPECS)).toHaveLength(72)
    expect(UNUSED_WIRE_COMMANDS).toEqual([
      'app_info',
      'file_create',
      'file_rename',
      'file_delete',
    ])
  })

  it('custom 只有 7 条：本地递归 / 哈希 / 会话 ID / 返回值归一', () => {
    const custom = Object.entries(COMMAND_SPECS)
      .filter(([, spec]) => spec.mode === 'custom')
      .map(([command]) => command)

    expect(custom.sort()).toEqual([
      'workspace.tree',
      'fs.read',
      'fs.write',
      'agent.send',
      'project.open',
      'project.create',
      'plugin_invoke_tool',
    ].sort())
  })

  it('void 的 18 条都按真实“成功无 data”登记', () => {
    const voidCommands = Object.entries(COMMAND_SPECS)
      .filter(([, spec]) => spec.mode === 'void')
      .map(([command]) => command)

    expect(voidCommands).toEqual([
      'search.start',
      'search.cancel',
      'bot.delete',
      'bot.start',
      'bot.stop',
      'bot_inject',
      'plugin_uninstall',
      'inspection_alert_set',
      'agent.cancel',
      'agent.approve',
      'agent_session_delete',
      'edit.apply',
      'edit.reject',
      'debug.set-breakpoints',
      'debug.resume',
      'debug.step',
      'deviceRevoke',
      'deviceRequest',
    ])
  })
})

describe('dispatchViaTauri：registry 驱动的通用转发', () => {
  it('plugin_uninstall 收到 data: null 算成功（不是“没有返回数据”）', async () => {
    const invoke = installFakeCore({ type: 'ok', data: null })

    await expect(
      dispatchViaTauri({ type: 'plugin_uninstall', pluginId: 'kb-answer' }),
    ).resolves.toBeNull()
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: { type: 'plugin_uninstall', pluginId: 'kb-answer' },
    })
  })

  it('inspection_alert_set 的缺省 silenceMinutes 落 null，data: null 算成功', async () => {
    const invoke = installFakeCore({ type: 'ok', data: null })

    await expect(
      dispatchViaTauri({ type: 'inspection_alert_set', botId: 'demo-bot', action: 'ack' }),
    ).resolves.toBeNull()
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: {
        type: 'inspection_alert_set',
        botId: 'demo-bot',
        action: 'ack',
        silenceMinutes: null,
      },
    })
  })

  it('可选字段 undefined 统一落 null，不把字段从 wire 上抹掉', async () => {
    const invoke = installFakeCore({ type: 'ok', data: {} })

    await expect(
      dispatchViaTauri({ type: 'bot.create', name: '新 Bot' }),
    ).resolves.toEqual({})
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: {
        type: 'bot_create',
        name: '新 Bot',
        platform: null,
        profile: null,
        connection: null,
        baseHash: null,
      },
    })
  })

  it('data 模式不接受 data: null：有返回值的命令不能被静默当空成功', async () => {
    installFakeCore({ type: 'ok', data: null })

    await expect(dispatchViaTauri({ type: 'release_publish' })).rejects.toThrow(IpcError)
    await expect(dispatchViaTauri({ type: 'release_publish' })).rejects.toThrow('没有返回数据')
  })

  it('空数组合法：diagnostics 不被当成“没有数据”', async () => {
    installFakeCore({ type: 'ok', data: [] })

    await expect(dispatchViaTauri({ type: 'diagnostics', path: null })).resolves.toEqual([])
  })

  it('plugin_invoke_tool 的 args 缺省补 {}，而不是 null', async () => {
    const invoke = installFakeCore({ type: 'ok', data: { ok: true } })

    await expect(
      dispatchViaTauri({
        type: 'plugin_invoke_tool',
        pluginId: 'kb-answer',
        toolId: 'ask',
      }),
    ).resolves.toEqual({ ok: true })
    expect(invoke).toHaveBeenCalledWith('dispatch', {
      command: {
        type: 'plugin_invoke_tool',
        pluginId: 'kb-answer',
        toolId: 'ask',
        args: {},
      },
    })
  })
})
