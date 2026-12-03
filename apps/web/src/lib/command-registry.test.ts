// @vitest-environment jsdom
/**
 * 命令注册表与通用 Tauri 转发的协议钉子。
 *
 * 这里不重测业务 handler，只钉两件事：
 * 1. registry 覆盖全部 111 条 UI 命令，`custom` / `void` 名单没有悄悄漂移；
 * 2. 通用转发真的把字段送到对应 wire 命令，且 `void` 命令的 `data: null`
 *    不再被当成"没有返回数据"的错误（`plugin_uninstall`、`inspection_alert_set`
 *    过去就是这条假失败）。
 */

import generatedCommandSource from '../generated/Command.ts?raw'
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
  it('覆盖 111 条命令，生成物里的 wire 命令全部有 UI 落点', () => {
    expect(ALL_WIRE_COMMANDS_COVERED).toBe(true)
    expect(COMMAND_INPUTS_MATCH_WIRE).toBe(true)
    expect(COMMAND_OUTPUTS_MATCH_WIRE).toBe(true)
    expect(Object.keys(COMMAND_SPECS)).toHaveLength(111)
    expect(UNUSED_WIRE_COMMANDS).toEqual([])
  })

  it('E-04：生成物 Command.ts 的 wire 判别值能被运行时注册表反查', () => {
    // 这条不是再抄一遍生成物：源是磁盘上的 `Command.ts`，期望集合来自运行时
    // 注册表（UI 命令 + 明确未使用命令）。生成物少一条、多一条、或某个 wire
    // 名只存在于 d.ts 却没接运行时，都会在这里红。
    const wireTypes = new Set<string>()
    for (const match of generatedCommandSource.matchAll(/"type": "([a-z0-9_]+)"/g)) {
      const wire = match[1]
      if (!wire) continue
      wireTypes.add(wire)
    }

    const runtimeTypes = new Set<string>([
      ...Object.values(COMMAND_SPECS).map((spec) => spec.wire),
      ...UNUSED_WIRE_COMMANDS,
    ])
    expect([...wireTypes].sort()).toEqual([...runtimeTypes].sort())
  })

  it('custom 只有 9 条：本地递归 / 哈希 / 会话 ID / 远程连接 / 返回值归一', () => {
    const custom = Object.entries(COMMAND_SPECS)
      .filter(([, spec]) => spec.mode === 'custom')
      .map(([command]) => command)

    expect(custom.sort()).toEqual([
      'workspace.tree',
      'fs.read',
      'fs.write',
      'file.create',
      'agent.send',
      'project.open',
      'project.create',
      'project.connect_remote',
      'plugin_invoke_tool',
    ].sort())
  })

  it('void 的 20 条都按真实“成功无 data”登记', () => {
    const voidCommands = Object.entries(COMMAND_SPECS)
      .filter(([, spec]) => spec.mode === 'void')
      .map(([command]) => command)

    expect(voidCommands).toEqual([
      'file.rename',
      'file.delete',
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


