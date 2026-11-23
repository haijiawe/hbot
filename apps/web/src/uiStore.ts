import { create } from 'zustand'

type Theme = 'light' | 'dark'

interface UIState {
  agentOpen: boolean
  commandOpen: boolean
  theme: Theme
  toast: string | null
  setAgentOpen: (open: boolean) => void
  setCommandOpen: (open: boolean) => void
  setTheme: (theme: Theme) => void
  toggleTheme: () => void
  flash: (message: string) => void
}

let toastTimer: number | undefined

function initialTheme(): Theme {
  if (document.documentElement.dataset.theme === 'dark') return 'dark'
  try {
    return localStorage.getItem('hbot.theme') === 'dark' ? 'dark' : 'light'
  } catch {
    return 'light'
  }
}

function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme
  try {
    localStorage.setItem('hbot.theme', theme)
  } catch {
    // 隐私模式 / 禁用 storage 时只影响记忆，不影响当前主题。
  }
}

export const useUIStore = create<UIState>((set, get) => ({
  agentOpen: false,
  commandOpen: false,
  theme: initialTheme(),
  toast: null,

  setAgentOpen: (agentOpen) => set({ agentOpen }),
  setCommandOpen: (commandOpen) => set({ commandOpen }),

  setTheme: (theme) => {
    applyTheme(theme)
    set({ theme })
  },

  toggleTheme: () => {
    const next = get().theme === 'light' ? 'dark' : 'light'
    applyTheme(next)
    set({ theme: next })
  },

  flash: (message) => {
    if (toastTimer !== undefined) window.clearTimeout(toastTimer)
    set({ toast: message })
    toastTimer = window.setTimeout(() => set({ toast: null }), 3_000)
  },
}))
