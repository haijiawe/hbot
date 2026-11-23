import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App'
import { useUIStore } from './uiStore'
import './styles/tokens.css'
import './styles/base.css'
import './styles/app.css'

document.title = 'BotDeck · Rust 项目库'

const params = new URLSearchParams(location.search)
const hashParams = new URLSearchParams(location.hash.replace(/^#/, ''))
const theme = params.get('theme') || hashParams.get('theme')
if (theme === 'dark' || theme === 'light') useUIStore.getState().setTheme(theme)
if ((params.get('agent') || hashParams.get('agent')) === '1') useUIStore.getState().setAgentOpen(true)

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)
