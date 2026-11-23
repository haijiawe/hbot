import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App'
import { installUiMock } from './ui-mock/install'
import { useStore } from './store'
import './styles/tokens.css'
import './styles/base.css'
import './styles/app.css'
import './styles/runtime.css'
import './styles/studio.css'
import './styles/surfaces.css'
import './styles/inspection.css'

if (import.meta.env.VITE_BOTDECK_BACKEND === '0') {
  installUiMock()
}

document.title = 'BotDeck · Bot 工坊与运行控制台'

const params = new URLSearchParams(location.search)
const hashParams = new URLSearchParams(location.hash.replace(/^#/, ''))
const theme = params.get('theme') || hashParams.get('theme')
const page = params.get('page') || hashParams.get('page')

if (theme === 'dark' || theme === 'light') useStore.getState().setTheme(theme)
if (page === 'bot') {
  useStore.getState().openBot(params.get('id') || hashParams.get('id') || 'qq-01')
} else if (page === 'project') {
  useStore.getState().openStudioProject(params.get('id') || hashParams.get('id') || 'faq-desk')
} else if (page) {
  const allowed = ['overview', 'bots', 'inspection', 'studio', 'roles', 'platforms', 'extensions', 'logs', 'settings'] as const
  if ((allowed as readonly string[]).includes(page)) {
    useStore.getState().setNav(page as (typeof allowed)[number])
  }
}
if ((params.get('agent') || hashParams.get('agent')) === '0') useStore.getState().setAgentOpen(false)

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)
