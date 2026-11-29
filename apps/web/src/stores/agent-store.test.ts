/**
 * agentStore 的事件归约 + 用户动作（无浏览器：`dispatch` 在 node 下走 `ipc-mock`）。
 *
 * 覆盖两件最容易回归的事：
 * - 流式输出必须拼在**同一条**消息上（每次 delta 新建一条 = 屏幕上刷屏）；
 * - Diff 与审批必须来自核心事件、答复必须真的下发命令（mock 返回 `null` 即视为接受）。
 */

import { beforeEach, describe, expect, it } from 'vitest'
import type { EditFile } from '../generated'
import type { CoreEvent } from '../lib/ipc'
import { editStats, useAgentStore } from './agent-store'

/** 一次跨文件的编辑：1 块删除 1 行、加 2 行。 */
const FILES: EditFile[] = [
  {
    path: 'src/a.ts',
    hunks: [
      {
        index: 0,
        oldStart: 1,
        oldLines: 1,
        newStart: 1,
        newLines: 2,
        lines: ['-旧的一行', '+新的一行', '+又一行'],
      },
    ],
  },
]

function delta(text: string): CoreEvent {
  return { type: 'agent.delta', sessionId: 'session-1', text }
}

function turn(state: 'running' | 'finished' | 'cancelled' | 'failed'): CoreEvent {
  return {
    type: 'agent.turn',
    sessionId: 'mock-session',
    state,
    error: state === 'failed' ? 'provider down' : null,
  }
}

function ingest(event: CoreEvent): void {
  useAgentStore.getState().ingestEvent(event)
}

beforeEach(() => {
  useAgentStore.setState({
    sessionId: null,
    sessions: [],
    messages: [],
    draft: '',
    sending: false,
    cancelling: false,
    step: 0,
    tool: null,
    tools: [],
    edit: null,
    approval: null,
    error: null,
    streamId: null,
  })
})

describe('agentStore.ingestEvent', () => {
  it('同一轮的两次 agent.delta 拼在一条消息上', () => {
    ingest(delta('我看了下 AGENTS.md，'))
    ingest(delta('先改 ipc.ts。'))

    const messages = useAgentStore.getState().messages
    expect(messages).toHaveLength(1)
    expect(messages[0]?.role).toBe('agent')
    expect(messages[0]?.text).toBe('我看了下 AGENTS.md，先改 ipc.ts。')
  })

  it('agent.diff 落成待审阅编辑，增删行数可从块里数出来', () => {
    ingest({ type: 'agent.diff', editId: 'edit-1', files: FILES })

    const edit = useAgentStore.getState().edit
    expect(edit?.editId).toBe('edit-1')
    expect(edit?.status).toBe('pending')
    expect(edit?.files).toEqual(FILES)
    expect(editStats(edit?.files ?? [])).toEqual({ added: 2, removed: 1 })
  })

  it('agent.step / agent.tool 反映最新进度', () => {
    ingest({ type: 'agent.step', sessionId: 'session-1', step: 3 })
    expect(useAgentStore.getState().step).toBe(3)

    const call = {
      id: 'call-1',
      sessionId: 'session-1',
      name: 'read_file',
      args: { path: 'AGENTS.md' },
      result: null,
      status: 'running',
      approval: null,
      createdAt: 1_700_000_000_000,
      finishedAt: null,
    } as const
    ingest({ type: 'agent.tool', sessionId: 'session-1', call })

    expect(useAgentStore.getState().tool?.name).toBe('read_file')
  })

  it('approval.request 落成审批卡片，未知事件被忽略', () => {
    ingest({
      type: 'approval.request',
      approvalId: 'approval-1',
      tool: 'write_file',
      args: { path: 'src/a.ts' },
      risk: 'medium',
    })
    ingest({ type: 'project.changed', path: 'src/a.ts', kind: 'updated' })

    const approval = useAgentStore.getState().approval
    expect(approval?.approvalId).toBe('approval-1')
    expect(approval?.tool).toBe('write_file')
    expect(approval?.risk).toBe('medium')
    expect(approval?.busy).toBe(false)
  })
})

describe('agentStore 用户动作', () => {
  it('答复审批后卡片消失（命令经 mock 下发成功）', async () => {
    ingest({
      type: 'approval.request',
      approvalId: 'approval-1',
      tool: 'write_file',
      args: {},
      risk: 'high',
    })

    await useAgentStore.getState().answerApproval('approve', true)

    expect(useAgentStore.getState().approval).toBeNull()
    expect(useAgentStore.getState().error).toBeNull()
  })

  it('接受编辑后状态变 accepted；拒绝后变 rejected', async () => {
    ingest({ type: 'agent.diff', editId: 'edit-1', files: FILES })

    await useAgentStore.getState().acceptEdit()
    expect(useAgentStore.getState().edit?.status).toBe('accepted')

    // 同一张卡片不接受第二次点击（状态已不是 pending）。
    await useAgentStore.getState().acceptEdit()
    expect(useAgentStore.getState().edit?.status).toBe('accepted')

    ingest({ type: 'agent.diff', editId: 'edit-2', files: FILES })
    await useAgentStore.getState().rejectEdit()
    expect(useAgentStore.getState().edit?.status).toBe('rejected')
  })

  it('首条消息带 sessionId: null，并保存核心返回的会话 ID 续用', async () => {
    await useAgentStore.getState().send('看看 AGENTS.md')

    const state = useAgentStore.getState()
    expect(state.sessionId).toBe('mock-session')
    // `agent_send` 只表示“已接受”，dispatch 返回不能把回合标成空闲。
    expect(state.sending).toBe(true)
    expect(state.messages[0]?.role).toBe('user')
    expect(state.messages[0]?.text).toBe('看看 AGENTS.md')

    ingest(turn('finished'))
    expect(useAgentStore.getState().sending).toBe(false)
  })

  it('agent.turn 是 busy 的唯一收口：running 保持发送中，finished 才解除', () => {
    ingest(turn('running'))
    expect(useAgentStore.getState().sending).toBe(true)

    ingest(delta('正在输出'))
    expect(useAgentStore.getState().sending).toBe(true)

    ingest(turn('finished'))
    expect(useAgentStore.getState().sending).toBe(false)
  })

  it('agent.turn failed 解除 busy 并把原因写进 error', () => {
    useAgentStore.setState({ sessionId: 'mock-session', sending: true })
    ingest(turn('failed'))

    const state = useAgentStore.getState()
    expect(state.sending).toBe(false)
    expect(state.error).toBe('provider down')
  })

  it('停止按钮只发 agent.cancel；cancelled 事件才解除 cancelling', async () => {
    ingest(turn('running'))
    await useAgentStore.getState().cancelTurn()

    const during = useAgentStore.getState()
    expect(during.cancelling).toBe(true)
    expect(during.sending).toBe(true)

    ingest(turn('cancelled'))
    const after = useAgentStore.getState()
    expect(after.cancelling).toBe(false)
    expect(after.sending).toBe(false)
  })

  it('sessionId 还没回来时点停止给出可见错误，不静默吞掉', async () => {
    useAgentStore.setState({ sending: true, sessionId: null, error: null })

    await useAgentStore.getState().cancelTurn()

    const state = useAgentStore.getState()
    expect(state.cancelling).toBe(false)
    expect(state.error).toContain('会话 ID 还没返回')
  })

  it('工具调用按 call id 累积成历史，重复事件只更新同一条', () => {
    const call = {
      id: 'call-1',
      sessionId: 'mock-session',
      name: 'read_file',
      args: { path: 'src/main.ts' },
      result: { content: 'ok' },
      status: 'succeeded',
      approval: null,
      createdAt: 1,
      finishedAt: 2,
    } as const
    ingest({ type: 'agent.tool', sessionId: 'mock-session', call })
    ingest({ type: 'agent.tool', sessionId: 'mock-session', call })

    expect(useAgentStore.getState().tools).toHaveLength(1)
    expect(useAgentStore.getState().tool?.id).toBe('call-1')
  })

  it('删除当前会话后回到新会话；会话列表同步去掉这一条', async () => {
    useAgentStore.setState({
      sessionId: 'session-old',
      sessions: [
        {
          sessionId: 'session-old',
          title: '旧会话',
          updatedAt: 1,
          messageCount: 2,
          busy: false,
          usage: { promptTokens: 0, completionTokens: 0, totalTokens: 0, turns: 0 },
        },
      ],
      messages: [{ id: 'm1', role: 'user', text: '旧消息', at: 1 }],
    })

    await useAgentStore.getState().deleteSession('session-old')

    const state = useAgentStore.getState()
    expect(state.sessionId).toBeNull()
    expect(state.sessions).toHaveLength(0)
    expect(state.messages).toHaveLength(1)
    expect(state.messages[0]?.role).toBe('system')
  })

  it('回合进行中拒绝切换/删除会话，并把原因写进 error', async () => {
    useAgentStore.setState({
      sessions: [
        {
          sessionId: 'session-1',
          title: '会话一',
          updatedAt: 1,
          messageCount: 1,
          busy: false,
          usage: { promptTokens: 0, completionTokens: 0, totalTokens: 0, turns: 0 },
        },
      ],
      sending: true,
    })

    await useAgentStore.getState().openSession('session-1')
    expect(useAgentStore.getState().error).toContain('结束')

    useAgentStore.setState({ sending: true, error: null })
    await useAgentStore.getState().deleteSession('session-1')
    expect(useAgentStore.getState().error).toContain('结束')
    expect(useAgentStore.getState().sessions).toHaveLength(1)
  })
})
describe('agentStore.newSession', () => {
  it('清空会话与消息，回到还没开始的状态', async () => {
    await useAgentStore.getState().send('看看 AGENTS.md')
    expect(useAgentStore.getState().messages.length).toBeGreaterThan(0)
    ingest(turn('finished'))

    useAgentStore.getState().newSession()

    const state = useAgentStore.getState()
    expect(state.sessionId).toBeNull()
    expect(state.messages).toHaveLength(1)
    expect(state.messages[0]?.role).toBe('system')
    expect(state.error).toBeNull()
    expect(state.edit).toBeNull()
    expect(state.approval).toBeNull()
  })

  it('有待答复的审批时拒绝开新会话，并把原因写进 error', () => {
    ingest({
      type: 'approval.request',
      approvalId: 'approval-1',
      tool: 'write_file',
      args: {},
      risk: 'high',
    })

    useAgentStore.getState().newSession()

    const state = useAgentStore.getState()
    expect(state.approval?.approvalId).toBe('approval-1')
    expect(state.error).toContain('审批')
  })

  it('有在途请求时不动消息（不许把正在跑的那轮丢掉）', () => {
    useAgentStore.setState({ sending: true })
    ingest(delta('正在输出'))

    useAgentStore.getState().newSession()

    const state = useAgentStore.getState()
    expect(state.sending).toBe(true)
    expect(state.messages.some((m) => m.text === '正在输出')).toBe(true)
  })
})
