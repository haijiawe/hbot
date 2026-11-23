import { Icon } from './Icon'
import { platformMeta } from '../data'
import { ADAPTER_STATE_TEXT } from '../platformCapabilities'
import { useStore } from '../store'
import type { Bot, BotStatus } from '../types'

const statusText: Record<BotStatus, string> = {
  online: '在线',
  degraded: '抖动',
  offline: '离线',
  starting: '启动中',
  stopping: '停止中',
}

export function BotCard({ bot }: { bot: Bot }) {
  const selected = useStore((s) => s.selectedBotId === bot.id)
  const openBot = useStore((s) => s.openBot)
  const toggleBot = useStore((s) => s.toggleBot)
  const restartBot = useStore((s) => s.restartBot)
  const adapters = useStore((s) => s.adapters)
  const adapter = adapters.find((a) => a.botId === bot.id)
  const meta = platformMeta[bot.platform]
  const busy = bot.status === 'starting' || bot.status === 'stopping'
  const running = bot.status !== 'offline' && bot.status !== 'stopping'

  return (
    <div className="bot-card card" data-selected={selected} onClick={() => openBot(bot.id)} role="button" tabIndex={0}>
      <div className="bot-card-top">
        <span className="platform-badge" style={{ background: meta.color }}>
          {meta.short}
        </span>
        <div style={{ minWidth: 0 }}>
          <div className="bot-name">{bot.name}</div>
          <div className="bot-account">{bot.account}</div>
          <div className="bot-proc" data-live={bot.pid ? 'on' : 'off'}>
            {bot.pid ? `进程 ${bot.pid} · 端口 ${bot.port}` : `未运行 · 端口 ${bot.port}`}
          </div>
          {adapter && (
            <div className="bot-adapter" data-state={adapter.state}>
              适配器 · {ADAPTER_STATE_TEXT[adapter.state]}
            </div>
          )}
        </div>
        <span className="bot-status">
          <span className={`dot dot--${bot.status}`} />
          {statusText[bot.status]}
        </span>
      </div>

      <div className="bot-metrics">
        <div className="bot-metric">
          <b className="num">{bot.latency ? `${bot.latency}ms` : '—'}</b>
          <span>延迟</span>
        </div>
        <div className="bot-metric">
          <b className="num">{bot.messages.toLocaleString()}</b>
          <span>已处理</span>
        </div>
        <div className="bot-metric">
          <b className="num">{bot.successRate ? `${bot.successRate}%` : '—'}</b>
          <span>成功率</span>
        </div>
      </div>

      <div className="bot-card-foot">
        <button
          className="btn btn--sm"
          disabled={busy}
          onClick={(e) => {
            e.stopPropagation()
            toggleBot(bot.id)
          }}
        >
          <Icon name={running ? 'pause' : 'play'} size={12} />
          {running ? '停止' : '启动'}
        </button>
        <button
          className="btn btn--sm"
          disabled={busy}
          onClick={(e) => {
            e.stopPropagation()
            restartBot(bot.id)
          }}
        >
          <Icon name="refresh" size={12} />
          重启
        </button>
      </div>
    </div>
  )
}
