/**
 * 人工工单面板：只读展示 chat / workflow 模板写入 `bot_kv` 的 `ticket:` 记录。
 *
 * 这里不做接管、不改状态、不发消息：人工接入的写入口还没定（`ctx.send`
 * 还是后台工单系统），先让运营能看见「谁在等人工」。数据复用
 * `job-snapshot` 的轮询，避免三个面板各打一轮 `bot_tickets`。
 */

import { useJobSnapshot } from '../../lib/job-snapshot'

const STATUS_LABEL: Record<string, string> = {
  open: '待接入',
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

export function TicketsBoard({ botId, botName }: { botId: string; botName: string }) {
  const snapshot = useJobSnapshot(botId)
  const tickets = snapshot.botId === botId ? snapshot.tickets : []
  const openCount = tickets.filter((ticket) => ticket.status === 'open').length

  return (
    <section className="bd-card" data-testid="tickets-board">
      <header className="bd-card__head">
        <div>
          <h2>人工工单</h2>
          <p>
            {botId.length === 0
              ? '先选择一个 Bot；工单来自 chat / workflow 模板的 `ticket:` KV 记录。'
              : `${botName} · 待接入 ${openCount} 条；只读，不会改人工状态。`}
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
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
