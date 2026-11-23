import { useEffect } from 'react'
import { AgentPanel } from './components/AgentPanel'
import { CommandPalette } from './components/CommandPalette'
import { CreateBotModal } from './components/CreateBotModal'
import { NewStudioModal } from './components/NewStudioModal'
import { Header } from './components/Header'
import { Sidebar } from './components/Sidebar'
import { StudioDock } from './components/StudioDock'
import { BotDetail } from './pages/BotDetail'
import { Bots } from './pages/Bots'
import { Extensions } from './pages/Extensions'
import { Inspection } from './pages/Inspection'
import { Logs } from './pages/Logs'
import { Overview } from './pages/Overview'
import { Platforms } from './pages/Platforms'
import { Roles } from './pages/Roles'
import { Settings } from './pages/Settings'
import { Studio } from './pages/Studio'
import { useStore } from './store'
import { STUDIO_STATUS } from './studioData'
import type { BotStatus, NavKey } from './types'

const STATUS_TEXT: Record<BotStatus, string> = {
  online: '在线',
  degraded: '抖动',
  offline: '离线',
  starting: '启动中',
  stopping: '停止中',
}

const titles: Record<NavKey, { title: string; sub: string }> = {
  overview: { title: '启动台', sub: '启动、接管与守护每一个 Bot 实例' },
  bots: { title: 'Bot 实例', sub: '每实例一条独立进程 · 启停与健康状态' },
  inspection: { title: '运行巡检', sub: '适配器状态 · 心跳延迟 · 错误率与恢复' },
  studio: { title: 'Bot 工坊', sub: '从需求到可运行 Bot · 模板 / 生成 / 校验 / 发布' },
  roles: { title: '角色库', sub: '可复用人设资产 · 身份 / 语气 / 职责 / 边界 / 提示词' },
  platforms: { title: '平台接入', sub: 'OneBot / 长连接 / Token · 统一适配层' },
  extensions: { title: '能力中心', sub: 'Agent 工具矩阵 · Bot 插件在 Bot 后台' },
  logs: { title: '运行日志', sub: '子进程标准输出实时汇聚 · 按级别过滤' },
  settings: { title: '设置', sub: '集群参数、凭据与默认策略' },
}

const pages: Record<NavKey, () => React.ReactElement> = {
  overview: Overview,
  bots: Bots,
  inspection: Inspection,
  studio: Studio,
  roles: Roles,
  platforms: Platforms,
  extensions: Extensions,
  logs: Logs,
  settings: Settings,
}

export default function App() {
  const nav = useStore((s) => s.nav)
  const agentOpen = useStore((s) => s.agentOpen)
  const toast = useStore((s) => s.toast)
  const bots = useStore((s) => s.bots)
  const botView = useStore((s) => s.botView)
  const createOpen = useStore((s) => s.createOpen)
  const newProjectOpen = useStore((s) => s.newProjectOpen)
  const studioProjectId = useStore((s) => s.studioProjectId)
  const studioProjects = useStore((s) => s.studioProjects)
  const startPolling = useStore((s) => s.startPolling)
  const hydrateStudio = useStore((s) => s.hydrateStudio)
  const setCommandOpen = useStore((s) => s.setCommandOpen)
  const Page = pages[nav]
  const t = titles[nav]
  const activeBot = nav === 'bots' && botView ? bots.find((b) => b.id === botView) : undefined
  const activeStudio = nav === 'studio' && studioProjectId ? studioProjects.find((p) => p.id === studioProjectId) : undefined

  useEffect(() => {
    startPolling()
    void hydrateStudio()
  }, [startPolling, hydrateStudio])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setCommandOpen(true)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [setCommandOpen])

  const online = bots.filter((b) => b.status === 'online').length
  const degraded = bots.filter((b) => b.status === 'degraded').length
  const offline = bots.filter((b) => b.status === 'offline' || b.status === 'stopping').length
  const sub = activeBot
    ? `${STATUS_TEXT[activeBot.status]} · 进程 ${activeBot.pid ?? '—'} · 端口 ${activeBot.port} · ${activeBot.platform.toUpperCase()}`
    : activeStudio
      ? `${STUDIO_STATUS[activeStudio.status]} · v${activeStudio.version} · ${activeStudio.lang === 'python' ? 'Python' : 'Node'} · ${activeStudio.channels.join(' / ')}`
      : nav === 'overview'
      ? `${bots.length} 个实例 · ${online} 在线 · ${degraded} 抖动 · ${offline} 离线`
      : t.sub

  return (
    <div className="app" data-agent={agentOpen}>
      <Sidebar />
      <main className="main">
        <Header title={activeBot ? activeBot.name : activeStudio ? activeStudio.name : t.title} sub={sub} />
        <div className="content">{activeBot ? <BotDetail /> : <Page />}</div>
      </main>
      {agentOpen && <AgentPanel />}
      {nav === 'studio' && studioProjectId && <StudioDock />}
      <CommandPalette />
      {createOpen && <CreateBotModal />}
      {newProjectOpen && <NewStudioModal />}
      {toast && <div className="toast">{toast}</div>}
    </div>
  )
}
