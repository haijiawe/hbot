/**
 * 会话面：当前 bot 已登记的会话（`bot_conversations`）。
 *
 * 这不是聊天窗口：消息内容在「日志」里（`run.log`），这里只回答"有哪些会话、
 * 各自是什么形态"，以及给本地试跑一个入口。
 *
 * 条数必须三态（docs/pitfalls.md 153）：`items` 的首帧是 `[]`，直接数出来是
 * "0 个会话"，而真相是"还没读"。所以只有 `loadedBotId === botId` 才敢显示条数；
 * 读失败保留上一批真值（那是刚读到的），只额外挂一行错与重试。
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { errorMessage } from '../../lib/format'
import type { ConversationSummary } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { ConversationFeatures } from './conversation-features'
import { BoundaryNote } from './boundary-note'
import '../../styles/features.css'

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
  // 哪个会话展开了功能包面板；同一时间只展开一个，避免多个面板各拉一次库。
  const [featuresOf, setFeaturesOf] = useState<string | null>(null)
  // 快速切 Bot 时，旧请求可能晚到；只让最后一次请求写状态。
  const seq = useRef(0)

  const load = useCallback(async () => {
    const mine = ++seq.current
    if (botId.length === 0) {
      setItems([])
      setError(null)
      setLoadedBotId(null)
      setLoading(false)
      return
    }
    setLoading(true)
    try {
      const rows = await dispatch({ type: 'bot_conversations', botId })
      if (seq.current !== mine) return
      setItems(rows ?? [])
      setError(null)
      setLoadedBotId(botId)
    } catch (cause) {
      if (seq.current !== mine) return
      // 会话表是运行时产物：bot 没跑过就可能是空的，也可能还没建表，原文给用户看。
      // 不清空 `items`：上一批真值还在，同一 bot 重试失败时页面不会退回"0 个"。
      setError('读取会话失败：' + errorMessage(cause))
    } finally {
      if (seq.current === mine) setLoading(false)
    }
  }, [botId])

  useEffect(() => {
    if (projectRoot === null) return
    if (bots.length === 0) void refresh()
    void load()
  }, [projectRoot, bots.length, refresh, load])

  const ready = botId.length > 0 && loadedBotId === botId

  return (
    <div className="wb-page wb-page--embedded">
      <header className="wb-head">
        <div className="wb-eyebrow">CONVERSATION OVERRIDES</div>
        <h2 className="wb-title">会话覆盖</h2>
        <span className="wb-pill">{pillOf(projectRoot, botId, ready, error, items.length)}</span>
        <div className="wb-actions">
          <button className="wb-btn" type="button" onClick={() => void load()} disabled={loading || botId.length === 0}>
            {loading ? '刷新中…' : '刷新'}
          </button>
        </div>
      </header>
      {projectRoot === null ? null : <BoundaryNote active="conversation" />}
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
          <p className="wb-note">
            <b>覆盖优先级</b>：本会话覆盖 → Bot 默认 → 项目清单默认。功能包定义属于项目，所有会话共用；
            每个会话只保存自己的开关覆盖。项目目录在「能力 → 项目功能包」。
          </p>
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
              {items.map((item) => (
                <li key={item.conversationId} className="wb-item wb-item--stack">
                  <div className="wb-item__main">
                    <span className="wb-item__name">{item.externalId}</span>
                    <span className="wb-item__meta">{item.kind}</span>
                  </div>
                  <button
                    type="button"
                    className="wb-btn wb-btn--sm"
                    aria-expanded={featuresOf === item.conversationId}
                    onClick={() =>
                      setFeaturesOf((current) => (current === item.conversationId ? null : item.conversationId))
                    }
                  >
                    管理覆盖
                  </button>
                  {featuresOf === item.conversationId ? (
                    <ConversationFeatures botId={botId} conversationId={item.conversationId} />
                  ) : null}
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </div>
  )
}
