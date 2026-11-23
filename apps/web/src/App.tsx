import { useEffect } from 'react'
import { CommandPalette } from './components/CommandPalette'
import { Header } from './components/Header'
import { NativeAgentPanel } from './components/NativeAgentPanel'
import { Sidebar } from './components/Sidebar'
import { Projects } from './pages/Projects'
import { rustProjectLibraryAvailable } from './projectsApi'
import { useUIStore } from './uiStore'

export default function App() {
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
          title="项目库"
          sub="projects/ 下的真实项目 · Rust 宿主负责扫描、进程启停与 Agent"
        />
        <div className="content">
          <Projects />
        </div>
      </main>
      {native && agentOpen && <NativeAgentPanel />}
      <CommandPalette />
      {toast && <div className="toast">{toast}</div>}
    </div>
  )
}
