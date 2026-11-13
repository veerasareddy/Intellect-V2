import { useEffect, useState, useRef, useCallback } from 'react'
import { apiUrl } from '../../config'

interface SitemapResult {
  id: string
  kind: string
  label: string
  description: string
  page: string | null
  endpoint: string | null
  tags: string[]
}

export function CommandPalette({ onNavigate }: { onNavigate?: (page: string) => void }) {
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [results, setResults] = useState<SitemapResult[]>([])
  const [selected, setSelected] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)

  // Cmd/Ctrl+K to open
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
        e.preventDefault()
        setOpen(prev => !prev)
      }
      if (e.key === 'Escape') setOpen(false)
    }
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [])

  useEffect(() => {
    if (open) {
      inputRef.current?.focus()
      setQuery('')
      setResults([])
      setSelected(0)
    }
  }, [open])

  const search = useCallback(async (q: string) => {
    if (!q.trim()) { setResults([]); return }
    try {
      const res = await fetch(apiUrl(`/api/sitemap/search?q=${encodeURIComponent(q)}`))
      const data = await res.json()
      setResults(data.results || [])
      setSelected(0)
    } catch { setResults([]) }
  }, [])

  useEffect(() => {
    const timer = setTimeout(() => search(query), 150)
    return () => clearTimeout(timer)
  }, [query, search])

  const handleSelect = (item: SitemapResult) => {
    if (item.page && onNavigate) {
      onNavigate(item.page.replace('/', ''))
    } else if (item.endpoint) {
      navigator.clipboard?.writeText(item.endpoint)
    }
    setOpen(false)
  }

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'ArrowDown') { e.preventDefault(); setSelected(s => Math.min(s + 1, results.length - 1)) }
    if (e.key === 'ArrowUp') { e.preventDefault(); setSelected(s => Math.max(s - 1, 0)) }
    if (e.key === 'Enter' && results[selected]) { handleSelect(results[selected]) }
  }

  if (!open) return null

  const kindColor: Record<string, string> = {
    page: '#2ecc71', endpoint: '#5dade2', action: '#ff6b6b', config: '#d8b35f', ws: '#b197fc', qa: '#73c2fb',
  }

  return (
    <div style={{ position: 'fixed', inset: 0, zIndex: 9999, display: 'flex', justifyContent: 'center', paddingTop: 120 }}
      onClick={() => setOpen(false)}>
      <div style={{ background: 'rgba(0,0,0,0.5)', position: 'fixed', inset: 0 }} />
      <div onClick={e => e.stopPropagation()}
        style={{ position: 'relative', width: 560, maxHeight: 420, background: '#0f172a', border: '1px solid #2a3a57', borderRadius: 16, overflow: 'hidden', boxShadow: '0 20px 60px rgba(0,0,0,0.5)' }}>
        <div style={{ padding: '12px 16px', borderBottom: '1px solid #1e293b' }}>
          <input ref={inputRef} value={query} onChange={e => setQuery(e.target.value)} onKeyDown={handleKeyDown}
            placeholder="Search pages, endpoints, actions..."
            style={{ width: '100%', background: 'transparent', border: 'none', outline: 'none', color: '#e2e8f0', fontSize: 15 }} />
        </div>
        <div style={{ maxHeight: 340, overflowY: 'auto' }}>
          {results.length === 0 && query && (
            <div style={{ padding: 20, textAlign: 'center', color: '#64748b', fontSize: 13 }}>No results</div>
          )}
          {results.map((item, i) => (
            <div key={item.id} onClick={() => handleSelect(item)}
              style={{ padding: '10px 16px', cursor: 'pointer', background: i === selected ? '#1e293b' : 'transparent', borderBottom: '1px solid #111827' }}>
              <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                <span style={{ fontSize: 10, padding: '2px 6px', borderRadius: 4, background: `${kindColor[item.kind] || '#94a3b8'}22`, color: kindColor[item.kind] || '#94a3b8', fontWeight: 700, textTransform: 'uppercase' }}>
                  {item.kind}
                </span>
                <span style={{ fontWeight: 600, fontSize: 13 }}>{item.label}</span>
              </div>
              <div style={{ fontSize: 11, color: '#64748b', marginTop: 2 }}>{item.description}</div>
            </div>
          ))}
        </div>
        <div style={{ padding: '8px 16px', borderTop: '1px solid #1e293b', fontSize: 11, color: '#475569' }}>
          ↑↓ navigate · Enter select · Esc close
        </div>
      </div>
    </div>
  )
}
