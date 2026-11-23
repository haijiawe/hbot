/**
 * 会话面：当前 bot 已登记的会话（`bot_conversations`）。
 *
 * 这不是聊天窗口：消息内容在「日志」里（`run.log`），这里只回答"有哪些会话、
 * 各自是什么形态、最近有没有在动、是不是在等用户回复"，以及给本地试跑一个入口。
 * 活动字段是只读聚合（`bot_conversations` 自带），刷新时一起更新；不要在这里
 * 二次查消息表。
 *
 * 条数必须三态（docs/pitfalls.md 153）：`items` 的首帧是 `[]`，直接数出来是
 * "0 个会话"，而真相是"还没读"。所以只有 `loadedBotId === botId` 才敢显示条数；
 * 读失败保留上一批真值（那是刚读到的），只额外挂一行错与重试。
 */

import { useCallback, useEffect, useState } from 'react'
import { errorMessage, formatCount, formatDayClock } from '../../lib/format'
import type { ConversationSummary } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'

type PendingWait = NonNullable<ConversationSummary['pendingWait']>

/** 最后活动时间：入站/出站取较晚的一条；都没有时返回 0（格式化成空串）。 */
function lastActivityAt(item: ConversationSummary): number {
  return Math.max(item.lastInboundAt ?? 0, item.lastOutboundAt ?? 0)
}

/** 一行讲清"在不在动"：条数 + 最后活动；没有消息时明确写"暂无活动"。 */
function activityLine(item: ConversationSummary): string {
  const counts = `入 ${formatCount(item.inboundCount)} · 出 ${formatCount(item.outboundCount)}`
  const last = formatDayClock(lastActivityAt(item))
  return last === ''
    ? `${item.kind} · ${counts} · 暂无活动`
    : `${item.kind} · ${counts} · 最后活动 ${last}`
}

/** 等待提示：prompt 是用户该回什么，deadline 是它什么时候过期。 */
function waitLine(wait: PendingWait): string {
  const deadline = formatDayClock(wait.deadline)
  return deadline === '' ? wait.prompt : `${wait.prompt}（截止 ${deadline}）`
}

function isOverdue(wait: PendingWait): boolean {
  return wait.deadline > 0 && wait.deadline <= Date.now()
}

/** pill 文案：未就绪不显示 0，失败不假装是空。 */
function pillOf(
  projectRoot: string | null,
  botId: string,
  ready: boolean,
  error: string | null,
  count: number,
): string {
  if (projectRoot === null) return '未打开项目'
  if (botId.length === 0) return '未选 bot'
  if (!ready) return error !== null ? '读不出' : '—'
  return count + ' 个已登记'
}

export function ConversationsView() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const setBottomPanelTab = useWorkspaceStore((state) => state.setBottomPanelTab)
  const botId = useRunStore((state) => state.botId)
  const bots = useRunStore((state) => state.bots)
  const refresh = useRunStore((state) => state.refresh)
  const [items, setItems] = useState<ConversationSummary[]>([])
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  // 已经读到过哪个 bot 的会话：与 `botId` 相等才算「就绪」。
  const [loadedBotId, setLoadedBotId] = useState<string | null>(null)

  const load = useCallback(async () => {
    if (botId.length === 0) {
      setItems([])
      setError(null)
      setLoadedBotId(null)
      return
    }
    setLoading(true)
    try {
      const rows = await dispatch({ type: 'bot_conversations', botId })
      setItems(rows)
      setError(null)
      setLoadedBotId(botId)
    } catch (cause) {
      // 会话表是运行时产物：bot 没跑过就可能是空的，也可能还没建表，原文给用户看。
      // 不清空 `items`：上一批真值还在，同一 bot 重试失败时页面不会退回"0 个"。
      setError('读取会话失败：' + errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }, [botId])

  useEffect(() => {
    if (projectRoot === null) return
    if (bots.length === 0) void refresh()
    void load()
  }, [projectRoot, bots.length, refresh, load])

  const ready = botId.length > 0 && loadedBotId === botId

  return (
    <div className="wb-page">
      <header className="wb-head">
        <div className="wb-eyebrow">CONVERSATIONS</div>
        <h2 className="wb-title">会话</h2>
        <span className="wb-pill">{pillOf(projectRoot, botId, ready, error, items.length)}</span>
        <div className="wb-actions">
          <button
            className="wb-btn"
            type="button"
            onClick={() => void load()}
            disabled={loading || botId.length === 0}
          >
            {loading ? '刷新中…' : '刷新'}
          </button>
        </div>
      </header>
      {projectRoot === null ? (
        <>
          <p className="wb-empty">先打开一个项目。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => showProjectDialog('open')}>
              打开项目…
            </button>
          </div>
        </>
      ) : botId.length === 0 ? (
        <>
          <p className="wb-empty">还没有选中的 bot：先在「首页」里选一个。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => setSidebarView('home')}>
              去首页选 bot
            </button>
          </div>
        </>
      ) : !ready ? (
        error !== null ? (
          <>
            <p className="wb-error" role="alert">
              {error}
            </p>
            <div className="wb-actions">
              <button className="wb-btn" type="button" onClick={() => void load()}>
                重试
              </button>
            </div>
          </>
        ) : (
          <p className="wb-empty" role="status">
            正在读取会话…
          </p>
        )
      ) : (
        <>
          {error !== null ? (
            <p className="wb-error" role="alert">
              {error}
            </p>
          ) : null}
          {items.length === 0 ? (
            <>
              <p className="wb-empty">
                还没有会话。启动 bot 后，平台上的第一条消息会在这里登记。本地平台在「试跑」里发一条就会建出
                local:default。
              </p>
              <div className="wb-actions">
                <button className="wb-btn" type="button" onClick={() => setSidebarView('home')}>
                  去首页启动 bot
                </button>
                <button className="wb-btn" type="button" onClick={() => setBottomPanelTab('tryrun')}>
                  试跑一条消息
                </button>
              </div>
            </>
          ) : (
            <ul className="wb-list">
              {items.map((item) => {
                const pending = item.pendingWait
                const overdue = pending !== null && isOverdue(pending)
                return (
                  <li key={item.conversationId} className="wb-item">
                    <div className="wb-item__main">
                      <span className="wb-item__name">{item.externalId}</span>
                      <span className="wb-item__meta">{activityLine(item)}</span>
                      {pending !== null ? (
                        <span className="wb-item__wait" title={waitLine(pending)}>
                          {waitLine(pending)}
                        </span>
                      ) : null}
                    </div>
                    {pending !== null ? (
                      <span className={'wb-tag ' + (overdue ? 'wb-tag--bad' : 'wb-tag--on')}>
                        {overdue ? '已超时' : '待回复'}
                      </span>
                    ) : null}
                  </li>
                )
              })}
            </ul>
          )}
        </>
      )}
    </div>
  )
}
