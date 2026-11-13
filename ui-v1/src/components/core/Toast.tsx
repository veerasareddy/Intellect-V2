/**
 * Simple toast notification system.
 * Usage: toast.success('Done!'), toast.error('Failed'), toast.info('Note')
 */

import { create } from 'zustand'
import { useEffect } from 'react'

type ToastType = 'success' | 'error' | 'info' | 'warning'

interface ToastItem {
  id: number
  type: ToastType
  message: string
}

interface ToastStore {
  toasts: ToastItem[]
  add: (type: ToastType, message: string) => void
  remove: (id: number) => void
}

let nextId = 1

const MAX_TOASTS = 2
const useToastStore = create<ToastStore>((set) => ({
  toasts: [],
  add: (type, message) => {
    const id = nextId++
    set((s) => {
      const next = [...s.toasts, { id, type, message }]
      return { toasts: next.slice(-MAX_TOASTS) }
    })
    setTimeout(() => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })), 6000)
  },
  remove: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}))

export const toast = {
  success: (msg: string) => useToastStore.getState().add('success', msg),
  error: (msg: string) => useToastStore.getState().add('error', msg),
  info: (msg: string) => useToastStore.getState().add('info', msg),
  warning: (msg: string) => useToastStore.getState().add('warning', msg),
}

const colors: Record<ToastType, { bg: string; border: string; color: string }> = {
  success: { bg: '#16a34a22', border: '#22c55e44', color: '#22c55e' },
  error: { bg: '#dc262622', border: '#ef444444', color: '#ef4444' },
  warning: { bg: '#ca8a0422', border: '#eab30844', color: '#eab308' },
  info: { bg: '#3b82f622', border: '#3b82f644', color: '#3b82f6' },
}

export function ToastContainer() {
  const toasts = useToastStore((s) => s.toasts)
  const remove = useToastStore((s) => s.remove)

  if (toasts.length === 0) return null

  return (
    <div style={{ position: 'fixed', top: 16, right: 16, zIndex: 99999, display: 'flex', flexDirection: 'column', gap: 8 }}>
      {toasts.map((t) => {
        const c = colors[t.type]
        return (
          <div
            key={t.id}
            onClick={() => remove(t.id)}
            style={{
              background: c.bg,
              border: `1px solid ${c.border}`,
              color: c.color,
              padding: '10px 18px',
              borderRadius: 8,
              fontSize: 12,
              fontWeight: 700,
              cursor: 'pointer',
              maxWidth: 350,
              boxShadow: '0 8px 24px rgba(0,0,0,0.5)',
              backdropFilter: 'blur(8px)',
            }}
          >
            {t.message}
          </div>
        )
      })}
    </div>
  )
}
