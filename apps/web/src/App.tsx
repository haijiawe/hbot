import { useEffect } from 'react'
import { CommandPalette } from './components/CommandPalette'
import { Header } from './components/Header'
import { NativeAgentPanel } from './components/NativeAgentPanel'
import { Sidebar } from './components/Sidebar'
import { Projects } from './pages/Projects'
import { Bots } from './pages/Bots'
import { Settings } from './pages/Settings'
import { rustProjectLibraryAvailable } from './projectsApi'
import { useUIStore } from './uiStore'

export default function App() {
  const page = useUIStore((s) => s.page)
  const agentOpen = useUIStore((s) => s.agentOpen)
  const toast = useUIStore((s) => s.toast)
  const setCommandOpen = useUIStore((s) => s.setCommandOpen)
  const native = rustProjectLibraryAvailable()

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault()
        setCommandOpen(true)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [setCommandOpen])

  return (
    <div className="app" data-agent={agentOpen}>
      <Sidebar />
      <main className="main">
        <Header
          title={page === 'bots' ? 'Bots' : page === 'settings' ? '设置' : '项目库'}
          sub={
            page === 'bots'
              ? '当前项目的 Bot 声明、运行状态、会话、作业与日志 · 全部来自 Rust IPC'
              : page === 'settings'
                ? '宿主模型、密钥存在性与命令沙箱的只读快照 · 配置只在 agent.json / 环境变量'
                : 'projects/ 下的真实项目 · Rust 宿主负责扫描、进程启停与 Agent'
          }
        />
        <div className="content">
          {page === 'bots' ? <Bots /> : page === 'settings' ? <Settings /> : <Projects />}
        </div>
      </main>
      {native && agentOpen && <NativeAgentPanel />}
      <CommandPalette />
      {toast && <div className="toast">{toast}</div>}
    </div>
  )
}
