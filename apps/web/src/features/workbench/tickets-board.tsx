/**
 * 人工工单面板：展示 chat / workflow 模板写入 `bot_kv` 的 `ticket:` 记录。
 *
 * 只做状态收口：结束、撤销、重新打开。不发消息、不接管会话——人工回复仍走平台侧。
 * 写入带 `expectedStatus`，两个人同时点同一张单时后手会看到冲突而不是互相覆盖。
 * 后端会顺带清 / 补 `handoff:`，让 Bot 在结单后恢复自动回复、重开时暂停。
 * 数据复用 `job-snapshot` 的轮询，避免三个面板各打一轮 `bot_tickets`。
 */

import { useState } from 'react'
import { errorMessage } from '../../lib/format'
import { setTicketStatus } from '../../lib/hub-api'
import { invalidateJobSnapshot, useJobSnapshot } from '../../lib/job-snapshot'
import type { TicketView } from '../../lib/ipc'

const STATUS_LABEL: Record<string, string> = {
  open: '待接入',
  claimed: '处理中',
  closed: '已结束',
  cancelled: '已撤销',
}

function statusLabel(status: string): string {
  return STATUS_LABEL[status] ?? status
}

function shortId(value: string | null): string {
  if (value === null || value.length === 0) return '—'
  return value.length <= 12 ? value : `${value.slice(0, 8)}…`
}

function timeLabel(value: number | null): string {
  if (value === null) return '时间未知'
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? '时间未知' : date.toLocaleString()
}

function doneLabel(status: string): string {
  if (status === 'open') return '重新打开'
  if (status === 'closed') return '标记结束'
  return '标记撤销'
}

export function TicketsBoard({ botId, botName }: { botId: string; botName: string }) {
  const snapshot = useJobSnapshot(botId)
  const tickets = snapshot.botId === botId ? (snapshot.tickets ?? []) : []
  const openCount = tickets.filter((ticket) => ticket.status === 'open').length
  const claimedCount = tickets.filter((ticket) => ticket.status === 'claimed').length
  const [busyId, setBusyId] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)

  async function act(ticket: TicketView, status: 'open' | 'closed' | 'cancelled') {
    setBusyId(ticket.id)
    setActionError(null)
    setNotice(null)
    try {
      await setTicketStatus(botId, ticket.id, status, ticket.status)
      setNotice(
        status === 'open'
          ? ticket.status === 'claimed'
            ? `已把「${ticket.id}」退回待接入。`
            : `已重新打开「${ticket.id}」。`
          : `已把「${ticket.id}」标记为${STATUS_LABEL[status]}。`,
      )
      invalidateJobSnapshot()
    } catch (cause) {
      setActionError(errorMessage(cause))
    } finally {
      setBusyId(null)
    }
  }

  return (
    <section className="bd-card" data-testid="tickets-board">
      <header className="bd-card__head">
        <div>
          <h2>人工工单</h2>
          <p>
            {botId.length === 0
              ? '先选择一个 Bot；工单来自 chat / workflow 模板的 `ticket:` KV 记录。'
              : `${botName} · 待接入 ${openCount} 条${claimedCount > 0 ? ` · 处理中 ${claimedCount} 条` : ''}；结束、撤销、退回或重新打开后会立即回读，并同步人工接管状态。`}
          </p>
        </div>
      </header>
      {botId.length === 0 ? (
        <p className="bd-inline-empty">还没有选中的 Bot。</p>
      ) : snapshot.error !== null ? (
        <p className="bd-form-error">{snapshot.error}</p>
      ) : !snapshot.loaded ? (
        <p className="bd-inline-empty">正在读取工单…</p>
      ) : tickets.length === 0 ? (
        <p className="bd-inline-empty">
          还没有工单。客服转人工，或 workflow 提交办理后，这里会出现记录。
        </p>
      ) : (
        <>
          {actionError !== null ? (
            <p className="bd-form-error" role="alert">
              {actionError}
            </p>
          ) : null}
          {notice !== null ? (
            <p className="bd-inline-note" role="status">
              {notice}
            </p>
          ) : null}
          <ul className="bd-ticket-list">
            {tickets.map((ticket) => (
              <li key={ticket.id} data-status={ticket.status}>
                <div className="bd-ticket-list__head">
                  <b>{ticket.id}</b>
                  <span
                    className={
                      ticket.status === 'open'
                        ? 'bd-chip bd-chip--warn'
                        : ticket.status === 'closed'
                          ? 'bd-chip bd-chip--ok'
                          : 'bd-chip'
                    }
                  >
                    {statusLabel(ticket.status)}
                  </span>
                  <small>{timeLabel(ticket.createdAt)}</small>
                </div>
                <p>{ticket.text}</p>
                <small>
                  {ticket.reason} · 会话 {shortId(ticket.conversationId)} · 用户{' '}
                  {shortId(ticket.senderId)}
                </small>
                <div className="bd-ticket-list__actions">
                  {ticket.status === 'open' || ticket.status === 'claimed' ? (
                    <button
                      type="button"
                      className="bd-btn bd-btn--sm"
                      disabled={busyId !== null}
                      onClick={() => void act(ticket, 'closed')}
                    >
                      {busyId === ticket.id ? '处理中…' : doneLabel('closed')}
                    </button>
                  ) : null}
                  {ticket.status === 'open' ? (
                    <button
                      type="button"
                      className="bd-btn bd-btn--sm"
                      disabled={busyId !== null}
                      onClick={() => void act(ticket, 'cancelled')}
                    >
                      {busyId === ticket.id ? '处理中…' : doneLabel('cancelled')}
                    </button>
                  ) : null}
                  {ticket.status !== 'open' ? (
                    <button
                      type="button"
                      className="bd-btn bd-btn--sm"
                      disabled={busyId !== null}
                      onClick={() => void act(ticket, 'open')}
                    >
                      {busyId === ticket.id
                        ? '处理中…'
                        : ticket.status === 'claimed'
                          ? '退回待接入'
                          : doneLabel('open')}
                    </button>
                  ) : null}
                </div>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  )
}
