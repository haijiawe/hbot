/**
 * agentStore：Agent 会话、流式输出、待审阅 Diff、审批。
 *
 * 输入全部来自核心事件（`agent.delta` / `agent.step` / `agent.tool` /
 * `approval.request` / `agent.diff`），用户动作全部经 `dispatch`：
 * - 会话 ID：第一条消息带 `sessionId: null`（= 新建），把核心回的 ID 存下来续用；
 * - 审批：`agent_approve`（`approvalId` + `decision` + `always`）；
 * - 编辑：`edit_apply`（`editId` + `acceptHunks`）/ `edit_reject`。
 *
 * 不引用 workspaceStore / runStore；也不直接改文件——写入必须由核心执行
 * （AGENTS.md §0.10：Agent 写入必须走 Diff，逐块接受/拒绝）。
 */

import { create } from 'zustand'
import type {
  AgentSessionCursor,
  AgentSessionSummary,
  AgentSessionUsage,
  EditFile,
  RiskLevel,
  ToolCall,
} from '../generated'
import type { EditApplyHooks } from '../lib/edit-apply'
import { errorMessage } from '../lib/format'
import type { CoreEvent } from '../lib/ipc'
import { dispatch } from '../lib/ipc'
import { log } from '../lib/log'

export type AgentRole = 'user' | 'agent' | 'system'

export interface AgentMessage {
  id: string
  role: AgentRole
  text: string
  at: number
}

export type AgentDiffStatus = 'pending' | 'accepted' | 'rejected' | 'undone'

/** 待审阅的一次编辑（`agent.diff` 事件）：可能跨多个文件，按块接受。 */
export interface PendingEdit {
  editId: string
  files: EditFile[]
  status: AgentDiffStatus
}

/** 待答复的审批（`approval.request` 事件）：问是非，不是问内容。 */
export interface PendingApproval {
  approvalId: string
  tool: string
  risk: RiskLevel
  /** 工具参数原样展示（拓扑未知，渲染时再 stringify）。 */
  args: unknown
  /** 正在回传答复（防重复点击）。 */
  busy: boolean
}

export type ApprovalDecisionInput = 'approve' | 'deny'

/** 与核心 `SESSION_LIST_LIMIT` 对齐：一页最多 200 条，满了才可能还有下一页。 */
const SESSION_PAGE_SIZE = 200

export interface AgentState {
  /** 核心分配的会话 ID；`null` = 还没发过消息（下一条会新建会话）。 */
  sessionId: string | null
  /** 最近会话列表（已落盘的 + 本进程内存里的）；面板启动时读一次。 */
  sessions: AgentSessionSummary[]
  /** 第一页之后可能还有更多历史（后端单页上限 200）。 */
  sessionsHasMore: boolean
  /** 正在追加下一页历史。 */
  sessionsLoadingMore: boolean
  /** 本会话累计 token 与回合数；`null` = 还没有已落盘的会话或旧会话没记录。 */
  usage: AgentSessionUsage | null
  messages: AgentMessage[]
  draft: string
  /** 消息命令在途（`agent_send` 已接受，回合还没收口）。 */
  sending: boolean
  /** 已发出 `agent.cancel`，等待核心发 `agent.turn cancelled`。 */
  cancelling: boolean
  /** 最近一次 `agent.step` 的步号（0 = 还没有）。 */
  step: number
  /** 最近一次 `agent.tool` 的工具调用（含状态与结果）。 */
  tool: ToolCall | null
  /** 本会话工具调用历史（按完成顺序；同一 call id 只保留最新一条）。 */
  tools: ToolCall[]
  edit: PendingEdit | null
  approval: PendingApproval | null
  error: string | null
  /** 正在追加的流式消息 id：`agent.delta` 往这条上拼。 */
  streamId: string | null
  /** 自动回灌编译诊断已经发出的轮数（0–2）；用户手动发新消息时归零。 */
  autoFixAttempts: number

  setDraft: (draft: string) => void
  /**
   * 开一个新会话：`sessionId` 置回 null，下一条消息由核心新建。
   *
   * 有未处理完的审批或待审阅 Diff 时**拒绝**并写 `error`：那些卡片背后是核心正在等的
   * 一次真实动作，清掉界面等于让用户再也点不到它们（核心那边还挂着）。
   */
  newSession: () => void
  /**
   * 发一条用户消息。`autoFix` 只由诊断回灌内部使用：它不重置自动修复计数，
   * 否则“接受一次修复 → 又编译失败”会被当成用户的新请求，循环再也停不下来。
   */
  send: (text: string, options?: { autoFix?: boolean }) => Promise<void>
  /**
   * 自动回灌一次编译诊断（最多 2 轮）。Agent 忙或已到上限时静默不发，
   * 让问题面板留在用户眼前，而不是硬塞一条排队消息。
   */
  sendAutoFix: (text: string) => Promise<void>
  /** 拉取最近会话列表（面板启动、每轮结束后各一次）。 */
  loadSessions: () => Promise<void>
  /** 用上一页最后一行的游标再拉一页，追加到会话列表。 */
  loadMoreSessions: () => Promise<void>
  /** 切回一个已落盘的会话：恢复消息与工具卡，下一次 `send` 带同一个 ID。 */
  openSession: (sessionId: string) => Promise<void>
  /** 删除一个已落盘的会话；删的是当前会话时界面回到新会话。 */
  deleteSession: (sessionId: string) => Promise<void>
  /** 取消当前回合；按钮只在 `sending` 时可见，核心用取消令牌贯穿 provider/工具。 */
  cancelTurn: () => Promise<void>
  ingestEvent: (event: CoreEvent) => void
  answerApproval: (decision: ApprovalDecisionInput, always: boolean) => Promise<void>
  /**
   * 接受待审编辑。
   *
   * `selectedHunks` 是用户逐块勾选后要落的块序号；不传 = 全部接受（旧调用点口径）。
   * 空数组与“一块都没选”同义：不派发 `edit.apply`（核心把空列表当“全部拒绝”）。
   */
  acceptEdit: (hooks?: EditApplyHooks, selectedHunks?: readonly number[]) => Promise<void>
  rejectEdit: () => Promise<void>
  /**
   * 撤销**已经接受**的这次应用（回到应用前的文本）。
   *
   * 与拒绝的区别：拒绝 = 核心根本没写盘、缓冲区也没动；撤销 = 已经应用过了，现在退回。
   * 只有 `accepted` 能撤销（`pending` 应该点拒绝，`undone` / `rejected` 无处可退）。
   */
  undoEdit: (hooks?: EditApplyHooks) => Promise<void>
  dismissError: () => void
}

function nextId(prefix: string): string {
  return `${prefix}-${crypto.randomUUID()}`
}

/** 统计一次编辑的增删行数（DiffHunk 的行以 `+`/`-` 开头，与统一 diff 一致）。 */
export function editStats(files: EditFile[]): { added: number; removed: number } {
  let added = 0
  let removed = 0
  for (const file of files) {
    for (const hunk of file.hunks) {
      for (const line of hunk.lines) {
        if (line.startsWith('+')) added += 1
        else if (line.startsWith('-')) removed += 1
      }
    }
  }
  return { added, removed }
}

/** 全部块序号（"整份接受"用；核心要求显式列出接受的块）。 */
function allHunkIndices(files: EditFile[]): number[] {
  return files.flatMap((file) => file.hunks.map((hunk) => hunk.index))
}

/**
 * 新会话的开场白。做成函数而不是常量：`at` 必须是**当下**，
 * 否则用户开了第二个会话，第一条消息的时间还停在上次启动那一刻。
 */
function welcomeMessage(): AgentMessage {
  return {
    id: 'welcome',
    role: 'system',
    text: 'Agent 循环跑在核心（crates/hbot-agent）：这里显示它的流式输出，它的写入会以 Diff 卡片让你逐块审阅。',
    at: Date.now(),
  }
}
export const useAgentStore = create<AgentState>()((set, get) => ({
  sessionId: null,
  sessions: [],
  sessionsHasMore: false,
  sessionsLoadingMore: false,
  usage: null,
  messages: [welcomeMessage()],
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
  autoFixAttempts: 0,

  setDraft(draft) {
    set({ draft })
  },
  newSession() {
    const state = get()
    // 在途回合不清：清掉会让那一刻正在写的流式输出落到一条已经不在列表里的消息上。
    if (state.sending || state.cancelling) return
    if (state.approval !== null || (state.edit !== null && state.edit.status === 'pending')) {
      set({ error: '还有待答复的审批或待审阅的改动，先处理完再开新会话。' })
      return
    }
    set({
      sessionId: null,
      usage: null,
      messages: [welcomeMessage()],
      draft: '',
      step: 0,
      tool: null,
      tools: [],
      edit: null,
      approval: null,
      error: null,
      streamId: null,
      autoFixAttempts: 0,
    })
  },

  async send(text, options) {
    const trimmed = text.trim()
    if (trimmed.length === 0 || get().sending || get().cancelling) return

    const sessionId = get().sessionId
    set((state) => ({
      messages: [
        ...state.messages,
        { id: nextId('user'), role: 'user', text: trimmed, at: Date.now() },
      ],
      draft: '',
      sending: true,
      cancelling: false,
      error: null,
      // 新一轮：上一次的流式消息不能再被追加（否则两轮的话会粘成一条）。
      streamId: null,
      step: 0,
      tool: null,
      // 用户自己发的新请求 = 新的一轮；自动修复计数从头开始。
      autoFixAttempts: options?.autoFix === true ? state.autoFixAttempts : 0,
    }))

    try {
      const result = await dispatch({ type: 'agent.send', text: trimmed, sessionId })
      // **不要**在这里把 sending 置 false：agent_send 的语义是“已接受”，
      // 真正的回合收口只认 `agent.turn` finished/cancelled/failed。
      set({ sessionId: result.sessionId })
    } catch (error) {
      set({ sending: false, cancelling: false, error: `发送失败：${errorMessage(error)}` })
    }
  },

  async sendAutoFix(text) {
    const state = get()
    if (state.sending || state.cancelling || state.autoFixAttempts >= 2) return
    // 先占住这一轮，再走普通 send（autoFix 让 send 不再把它当成用户的新一轮）。
    set({ autoFixAttempts: state.autoFixAttempts + 1 })
    await get().send(text, { autoFix: true })
  },

  async loadSessions() {
    try {
      const sessions = await dispatch({ type: 'agent_sessions' })
      if (Array.isArray(sessions)) {
        set((current) => {
          const currentSummary = sessions.find(
            (item) => item.sessionId === current.sessionId,
          )
          return {
            sessions,
            // 只有第一页满了才显示“加载更多”；后端单页上限与这里一致。
            sessionsHasMore: sessions.length >= SESSION_PAGE_SIZE,
            // 回合收口后只刷新列表也能让用量卡跟上，不必等下一次切换会话。
            ...(currentSummary ? { usage: currentSummary.usage } : {}),
          }
        })
      }
    } catch (error) {
      // 列表读不到不该把正在跑的回合弄出红条；但也不能假装“没有会话”。
      log.error('[agent] 读取会话列表失败', error)
    }
  },

  async loadMoreSessions() {
    const state = get()
    if (!state.sessionsHasMore || state.sessionsLoadingMore || state.sessions.length === 0) return
    const last = state.sessions[state.sessions.length - 1]
    if (last === undefined) return
    const cursor: AgentSessionCursor = {
      updatedAt: last.updatedAt,
      sessionId: last.sessionId,
    }
    set({ sessionsLoadingMore: true })
    try {
      const page = await dispatch({
        type: 'agent_sessions_page',
        cursor,
        limit: SESSION_PAGE_SIZE,
      })
      if (!Array.isArray(page)) throw new Error('会话分页返回的不是数组')
      set((current) => {
        const known = new Set(current.sessions.map((item) => item.sessionId))
        const appended = page.filter((item) => !known.has(item.sessionId))
        return {
          sessions: [...current.sessions, ...appended],
          sessionsHasMore: page.length >= SESSION_PAGE_SIZE,
          sessionsLoadingMore: false,
        }
      })
    } catch (error) {
      set({ sessionsLoadingMore: false })
      log.error('[agent] 加载更多会话失败', error)
    }
  },

  async openSession(sessionId) {
    const state = get()
    if (state.sending || state.cancelling) {
      set({ error: '当前回合还没结束，先停止或等它完成再切换会话。' })
      return
    }
    const summary = state.sessions.find((item) => item.sessionId === sessionId)
    if (summary?.busy) {
      set({ error: '这个会话正在另一个回合里运行，等它完成再切回来。' })
      return
    }
    try {
      const view = await dispatch({ type: 'agent_session_load', sessionId })
      const restored: AgentMessage[] = view.messages.map((message, index) => ({
        id: `history-${view.sessionId}-${index}`,
        role:
          message.role === 'user'
            ? 'user'
            : message.role === 'agent'
              ? 'agent'
              : 'system',
        text: message.text,
        at: Number(message.at),
      }))
      set({
        sessionId,
        usage: view.usage,
        messages: [welcomeMessage(), ...restored],
        tools: view.tools,
        sending: false,
        cancelling: false,
        step: 0,
        tool: view.tools.length > 0 ? view.tools[view.tools.length - 1] : null,
        edit: null,
        approval: null,
        error: null,
        streamId: null,
        autoFixAttempts: 0,
      })
    } catch (error) {
      set({ error: `恢复会话失败：${errorMessage(error)}` })
    }
  },

  async deleteSession(sessionId) {
    const state = get()
    if (state.sending || state.cancelling) {
      set({ error: '当前回合还没结束，先停止或等它完成再删除会话。' })
      return
    }
    try {
      await dispatch({ type: 'agent_session_delete', sessionId })
      set((current) => ({
        sessions: current.sessions.filter((item) => item.sessionId !== sessionId),
        ...(current.sessionId === sessionId
          ? {
              sessionId: null,
              usage: null,
              messages: [welcomeMessage()],
              tools: [],
              step: 0,
              tool: null,
              edit: null,
              approval: null,
              error: null,
              streamId: null,
              autoFixAttempts: 0,
            }
          : {}),
      }))
    } catch (error) {
      set({ error: `删除会话失败：${errorMessage(error)}` })
    }
  },

  async cancelTurn() {
    const state = get()
    if (!state.sending || state.cancelling) return
    if (state.sessionId === null) {
      // `agent_send` 的 sessionId 还没回来时没有合法的取消目标。这里给出可见反馈，
      // 不静默 return（否则用户点了“停止”却什么都没发生）。
      set({ error: '会话 ID 还没返回，等“运行中”出现后再点停止。' })
      return
    }
    const sessionId = state.sessionId
    set({ cancelling: true, error: null })
    try {
      await dispatch({ type: 'agent.cancel', sessionId })
      // 核心收到取消后仍会跑完当前工具/请求，`agent.turn cancelled` 才是收口点。
    } catch (error) {
      set({ cancelling: false, error: `取消失败：${errorMessage(error)}` })
    }
  },

  ingestEvent(event) {
    switch (event.type) {
      case 'agent.turn': {
        const state = get()
        // 一个窗口只显示一个会话。第一条 send 时 sessionId 还是 null，running 先到也
        // 不是错误：把事件里的 ID 先记下，dispatch 返回后会再确认同一个值。
        if (state.sessionId !== null && state.sessionId !== event.sessionId) return
        if (event.state === 'running') {
          set({
            sessionId: event.sessionId,
            sending: true,
            cancelling: false,
            error: null,
          })
          return
        }
        set({
          sessionId: event.sessionId,
          sending: false,
          cancelling: false,
          error: event.state === 'failed' ? (event.error ?? '本轮失败，详见日志。') : state.error,
        })
        // 会话文件在 end_turn 才写；收口后刷新一次标题/时间/条数。
        void get().loadSessions()
        return
      }

      case 'agent.delta': {
        const state = get()
        const id = state.streamId ?? nextId('agent')
        const messages =
          state.streamId === null
            ? [
                ...state.messages,
                { id, role: 'agent' as const, text: event.text, at: Date.now() },
              ]
            : state.messages.map((message) =>
                message.id === id ? { ...message, text: message.text + event.text } : message,
              )
        set({ streamId: id, messages })
        return
      }

      case 'agent.step':
        set({ step: event.step })
        return

      case 'agent.tool': {
        const tools = get().tools.some((call) => call.id === event.call.id)
          ? get().tools.map((call) => (call.id === event.call.id ? event.call : call))
          : [...get().tools, event.call]
        set({ tool: event.call, tools })
        return
      }

      case 'approval.request':
        set({
          approval: {
            approvalId: event.approvalId,
            tool: event.tool,
            risk: event.risk,
            args: event.args,
            busy: false,
          },
        })
        return

      case 'agent.diff':
        set({ edit: { editId: event.editId, files: event.files, status: 'pending' } })
        return

      default:
        return
    }
  },

  async answerApproval(decision, always) {
    const approval = get().approval
    if (!approval || approval.busy) return

    set({ approval: { ...approval, busy: true }, error: null })
    try {
      await dispatch({
        type: 'agent.approve',
        approvalId: approval.approvalId,
        decision,
        always,
      })
      set({ approval: null })
    } catch (error) {
      // 保留卡片让用户重试：审批没送达时工具还卡在那里等。
      set({ approval: { ...approval, busy: false }, error: `审批失败：${errorMessage(error)}` })
    }
  },

  async acceptEdit(hooks, selectedHunks) {
    const edit = get().edit
    if (!edit || edit.status !== 'pending') return

    // 落盘前先按**缓冲区**校验（用户有未保存改动时，hunk 必须以屏幕上的文本为准）。
    // precheck 只返回"仍然要接受的块"：对不上缓冲区的文件整份剔掉，其余照常落盘。
    const known = new Set(allHunkIndices(edit.files))
    let acceptHunks =
      selectedHunks === undefined
        ? [...known]
        : [...new Set(selectedHunks.filter((index) => known.has(index)))].sort(
            (left, right) => left - right,
          )
    if (hooks?.precheck) {
      const planned = hooks.precheck({
        editId: edit.editId,
        files: edit.files,
        acceptHunks,
      })
      acceptHunks = planned.acceptHunks
    }

    if (acceptHunks.length === 0) {
      // 一块都没剩下（全部对不上缓冲区）：**不要**派发空 accept_hunks ——
      // 核心对空数组的语义是"丢弃这次编辑"，那样用户保存后连重试的机会都没有了。
      // 具体原因已经由 precheck 报进问题面板，这里只把卡片留在 pending。
      set({ error: '这次改动没有任何一块能安全落到当前缓冲区，见问题面板。' })
      return
    }

    try {
      await dispatch({
        type: 'edit.apply',
        editId: edit.editId,
        acceptHunks,
      })
      set({ edit: { ...edit, status: 'accepted' }, error: null })
    } catch (error) {
      // 核心拒绝（哈希过期 / 文件已被创建）时保留卡片：重新发起一次编辑即可。
      set({ error: `应用改动失败：${errorMessage(error)}` })
      return
    }

    // 落盘成功后才碰编辑器：一次应用 = 每个受影响的模型一个 undo 组
    // （具体分组在 `applyEditsAsOneUndoGroup`，本 store 不 import monaco）。
    if (hooks?.afterApply) {
      try {
        await hooks.afterApply({ editId: edit.editId, files: edit.files, acceptHunks })
      } catch (error) {
        set({ error: `改动已落盘，但同步到编辑器失败：${errorMessage(error)}` })
      }
    }
  },

  async rejectEdit() {
    const edit = get().edit
    if (!edit || edit.status !== 'pending') return

    try {
      await dispatch({ type: 'edit.reject', editId: edit.editId })
      set({ edit: { ...edit, status: 'rejected' } })
    } catch (error) {
      set({ error: `拒绝改动失败：${errorMessage(error)}` })
    }
  },

  async undoEdit(hooks) {
    const edit = get().edit
    // 只有"已经接受"能撤销；`pending` 该点拒绝，`rejected` / `undone` 没有可退的东西。
    if (!edit || edit.status !== 'accepted') return
    if (!hooks?.undo) {
      // 没有快照就不要假装撤回了：状态一旦改成 undone，用户会以为改动已经退回去。
      set({ error: '这次应用没有留下可撤销的编辑器快照，只能用编辑器自己的撤销。' })
      return
    }
    try {
      await hooks.undo({ editId: edit.editId })
      set({ edit: { ...edit, status: 'undone' }, error: null })
    } catch (error) {
      // 失败时保持 accepted：卡片仍显示"已接受 + 可撤销"，用户能再试一次。
      set({ error: `撤销这次应用失败：${errorMessage(error)}` })
    }
  },

  dismissError() {
    set({ error: null })
  },
}))