import { createContext, useContext, useState, type ReactNode } from 'react'

type UIMode = 'trader' | 'debug'

interface ModeContextValue {
  mode: UIMode
  setMode: (mode: UIMode) => void
}

const ModeContext = createContext<ModeContextValue>({ mode: 'trader', setMode: () => {} })

export function ModeProvider({ children }: { children: ReactNode }) {
  const [mode, setModeState] = useState<UIMode>(() => {
    try {
      const stored = localStorage.getItem('intellect_ui_mode')
      return stored === 'debug' ? 'debug' : 'trader'
    } catch {
      return 'trader'
    }
  })
  const setMode = (m: UIMode) => {
    setModeState(m)
    try {
      localStorage.setItem('intellect_ui_mode', m)
    } catch {
      // localStorage unavailable — fall back silently
    }
  }
  return <ModeContext.Provider value={{ mode, setMode }}>{children}</ModeContext.Provider>
}

export function useMode(): ModeContextValue {
  return useContext(ModeContext)
}
