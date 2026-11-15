/**
 * Scanner Configuration Section
 */

import { useEffect, useRef, useState } from 'react'
import {
  useScanners,
  useSaveScanner,
  useSaveScannerGlobal,
  useDeleteScanner,
} from '../../../hooks/useConfig'
import type { ScannerItem, ScannerGlobal } from '../../../services/api'
import type { ConfigSectionProps } from './types'
import { CustomScannerBuilder } from './CustomScannerBuilder'

function getScannerGroup(name: string): string {
  if (name.startsWith('ES_') || name.startsWith('ES-')) return 'ES'
  if (name.startsWith('NQ_') || name.startsWith('NQ-')) return 'NQ'
  if (name.startsWith('SPY_') || name.startsWith('SPY-')) return 'SPY'
  if (name.startsWith('QQQ_') || name.startsWith('QQQ-')) return 'QQQ'
  return 'OTHER'
}

function getGroupColor(group: string): string {
  const colors: Record<string, string> = { ES: '#22c55e', NQ: '#3b82f6', SPY: '#eab308', QQQ: '#a855f7', OTHER: '#64748b' }
  return colors[group] || '#64748b'
}

function formatScannerName(name: string): string {
  return name.length > 25 ? name.slice(0, 22) + '...' : name
}

export function ScannerSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const { data, isLoading } = useScanners(env)
  const saveScannerMutation = useSaveScanner(env)
  const saveGlobalMutation = useSaveScannerGlobal(env)
  const deleteScannerMutation = useDeleteScanner(env)

  const [search, setSearch] = useState('')
  const [groupFilter, setGroupFilter] = useState<string>('ALL')
  const [ownerFilter, setOwnerFilter] = useState<string>('all')
  const [showAddForm, setShowAddForm] = useState(false)
  const [newName, setNewName] = useState('')
  const [newPrefix, setNewPrefix] = useState('ES_')
  const [drafts, setDrafts] = useState<Record<string, Partial<ScannerItem>>>({})
  const [globalDraft, setGlobalDraft] = useState<Partial<ScannerGlobal>>({})
  const [botConfig, setBotConfig] = useState<Record<string, boolean>>({})
  const [editCustomScannerId, setEditCustomScannerId] = useState<string | null>(null)
  const [prefillScannerData, setPrefillScannerData] = useState<{ scannerId: string; name: string; direction: string; symbol: string } | null>(null)

  // Load scanner bot config
  useEffect(() => {
    fetch('/api/system/scanner-bot/config')
      .then(r => r.json())
      .then(d => {
        const map: Record<string, boolean> = {}
        for (const s of d.data?.scanners || []) map[s.scanner_name] = s.enabled
        setBotConfig(map)
      })
      .catch(() => {})
  }, [])

  const toggleBot = async (name: string, enabled: boolean) => {
    setBotConfig(prev => ({ ...prev, [name]: enabled }))
    try {
      await fetch('/api/system/scanner-bot/config', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ [name]: enabled }),
      })
    } catch {}
  }
  const scanners = data?.data?.scanners || {}
  const global = data?.data?.global || { email_all: false, telegram_all: true, es_only_mode: false, es_market_gate_enabled: true, live_detection_enabled: false, es_enabled: true, spx_enabled: true, spy_enabled: false, qqq_enabled: false, nq_enabled: false, vix_enabled: false }

  const names = Object.keys(scanners).sort()
  const hasScannerDrafts = Object.keys(drafts).length > 0
  const hasGlobalChanges = Object.keys(globalDraft).length > 0
  const enabledCount = names.filter(n => (drafts[n]?.enabled ?? scanners[n]?.enabled) !== false).length
  const telegramCount = names.filter(n => drafts[n]?.telegram ?? scanners[n]?.telegram).length
  const emailCount = names.filter(n => drafts[n]?.email ?? scanners[n]?.email).length

  const filtered = names.filter(n => {
    if (search && !n.toLowerCase().includes(search.toLowerCase())) return false
    if (groupFilter !== 'ALL' && getScannerGroup(n) !== groupFilter) return false
    const owner = drafts[n]?.owner ?? scanners[n]?.owner ?? 'Veera'
    if (ownerFilter !== 'all' && owner !== ownerFilter) return false
    return true
  })

  useEffect(() => {
    setDrafts({})
    setGlobalDraft({})
    setSearch('')
    setGroupFilter('ALL')
    setOwnerFilter('all')
    setShowAddForm(false)
    setNewName('')
    setNewPrefix('ES_')
  }, [env])

  const updateDraft = (name: string, field: keyof ScannerItem, value: unknown) => {
    setDrafts(d => ({ ...d, [name]: { ...d[name], [field]: value } }))
  }

  const saveScanner = async (name: string, options?: { silent?: boolean }) => {
    const current = scanners[name] || {}
    const draft = drafts[name] || {}
    const merged = { ...current, ...draft }
    try {
      await saveScannerMutation.mutateAsync({ name, data: merged })
      setDrafts(d => { const next = { ...d }; delete next[name]; return next })
      onConfigChanged()
      if (!options?.silent) {
        showToast('ok', `Scanner "${name}" saved`)
      }
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Save failed') }
  }

  const handleDeleteScanner = async (name: string) => {
    if (!confirm(`Delete scanner "${name}"?`)) return
    try {
      // F2: Use ONE canonical delete path. The backend POST /api/config/scanner-delete
      // delegates to CustomScannerEngine.delete_scanner() for custom scanners.
      // No second DELETE call needed.
      const res = await deleteScannerMutation.mutateAsync(name)
      // Check if deletion was rejected due to dependencies
      if (res?.data?.status === 'rejected') {
        showToast('err', res.data.reason || `Cannot delete: scanner is used by active strategies`)
        return
      }
      onConfigChanged()
      showToast('ok', `Scanner "${name}" deleted`)
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Delete failed') }
  }

  const saveGlobal = async () => {
    if (!hasGlobalChanges) return
    try {
      await saveGlobalMutation.mutateAsync({ ...global, ...globalDraft })
      setGlobalDraft({})
      onConfigChanged()
      showToast('ok', 'Global settings saved')
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Save failed') }
  }

  const addScanner = async () => {
    const name = (newPrefix + newName.toUpperCase()).replace(/\s+/g, '_')
    if (!name || names.includes(name)) { showToast('err', 'Invalid or duplicate name'); return }
    try {
      await saveScannerMutation.mutateAsync({ name, data: { enabled: true, telegram: false, email: false, owner: 'Veera' } })
      setNewName('')
      setShowAddForm(false)
      onConfigChanged()
      showToast('ok', `Scanner "${name}" created`)
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Create failed') }
  }

  const bulkToggle = (field: 'enabled' | 'telegram' | 'email', value: boolean) => {
    filtered.forEach(n => updateDraft(n, field, value))
  }

  const saveAll = async () => {
    const pending = Object.keys(drafts)
    if (pending.length === 0) return
    try {
      await Promise.all(pending.map(name => saveScannerMutation.mutateAsync({ name, data: { ...(scanners[name] || {}), ...(drafts[name] || {}) } })))
      setDrafts({})
      onConfigChanged()
      showToast('ok', `Saved ${pending.length} scanner${pending.length === 1 ? '' : 's'}`)
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Save failed')
    }
  }

  // Register save for "Save & Apply"
  const hasDrafts = Object.keys(drafts).length > 0 || Object.keys(globalDraft).length > 0
  const saveAllRef = useRef(async () => { await saveAll(); await saveGlobal() })
  useEffect(() => { saveAllRef.current = async () => { await saveAll(); await saveGlobal() } })
  useEffect(() => {
    if (!registerSave) return
    registerSave('scanner', hasDrafts ? () => saveAllRef.current() : null)
    return () => { registerSave('scanner', null) }
  }, [hasDrafts, registerSave])

  if (isLoading) return <div className="scanner-loading">Loading scanners...</div>

  return (
    <div className="scanner-section">
      {/* Custom Scanner Builder — Elite-grade rule-based scanner creation */}
      <CustomScannerBuilder showToast={showToast} editScannerId={editCustomScannerId} onEditDone={() => { setEditCustomScannerId(null); setPrefillScannerData(null) }} prefillData={prefillScannerData} />

      {/* Global Overrides */}
      <div className="scanner-global-section">
        <div className="scanner-section-header">
          <span className="scanner-section-icon">⚙️</span>
          <span className="scanner-section-title">Global Overrides</span>
        </div>
        <div className="scanner-global-grid">
          {[
            { id: 'live_detection_enabled', label: '⚡ Live Detection', sub: 'Instant intra-bar signal detection (tick-level)', icon: '⚡' },
            { id: 'email_all', label: 'Email All', sub: 'Send email for all scanner alerts', icon: '📧' },
            { id: 'telegram_all', label: 'Telegram All', sub: 'Send Telegram for all scanner alerts', icon: '📱' },
            { id: 'es_only_mode', label: 'ES Only Mode', sub: 'Only run ES-based scanners', icon: '📊' },
            { id: 'es_market_gate_enabled', label: 'ES Market Gate', sub: 'Gate scanners on ES market hours', icon: '🚪' },
          ].map(item => (
            <div key={item.id} className="scanner-global-item">
              <div className="scanner-global-info">
                <span className="scanner-global-icon">{item.icon}</span>
                <div>
                  <div className="scanner-global-label">{item.label}</div>
                  <div className="scanner-global-sublabel">{item.sub}</div>
                </div>
              </div>
              <label className="toggle">
                <input type="checkbox" 
                  checked={globalDraft[item.id as keyof ScannerGlobal] ?? global[item.id as keyof ScannerGlobal] ?? false}
                  onChange={e => setGlobalDraft(d => ({ ...d, [item.id]: e.target.checked }))} />
                <span className="slider" />
              </label>
            </div>
          ))}
        </div>

        {/* Symbol Enable Toggles */}
        <div style={{ marginTop: 16 }}>
          <div className="scanner-section-header" style={{ marginBottom: 8 }}>
            <span className="scanner-section-icon">🎯</span>
            <span className="scanner-section-title">Symbol Scanner Fusion</span>
          </div>
          <div style={{ color: '#64748b', fontSize: 11, marginBottom: 10 }}>
            Controls which symbol signals reach the strategy engine. Disabled symbols are scanned but their signals are dropped before strategy evaluation.
          </div>
          <div className="scanner-global-grid">
            {[
              { id: 'es_enabled', label: 'ES', sub: 'ES futures scanner signals', icon: '🟢' },
              { id: 'spx_enabled', label: 'SPX', sub: 'SPX index scanner signals', icon: '🟢' },
              { id: 'spy_enabled', label: 'SPY', sub: 'SPY ETF scanner signals', icon: '🟡' },
              { id: 'qqq_enabled', label: 'QQQ', sub: 'QQQ ETF scanner signals', icon: '🟣' },
              { id: 'nq_enabled', label: 'NQ', sub: 'NQ futures scanner signals', icon: '🔵' },
              { id: 'vix_enabled', label: 'VIX', sub: 'VIX regime scanner signals', icon: '🔴' },
            ].map(item => (
              <div key={item.id} className="scanner-global-item">
                <div className="scanner-global-info">
                  <span className="scanner-global-icon">{item.icon}</span>
                  <div>
                    <div className="scanner-global-label">{item.label}</div>
                    <div className="scanner-global-sublabel">{item.sub}</div>
                  </div>
                </div>
                <label className="toggle">
                  <input type="checkbox" 
                    checked={globalDraft[item.id as keyof ScannerGlobal] ?? global[item.id as keyof ScannerGlobal] ?? false}
                    onChange={e => setGlobalDraft(d => ({ ...d, [item.id]: e.target.checked }))} />
                  <span className="slider" />
                </label>
              </div>
            ))}
          </div>
        </div>

        <button className="btn btn-green" style={{ marginTop: 12 }} onClick={saveGlobal} disabled={!hasGlobalChanges || saveGlobalMutation.isPending}>
          {saveGlobalMutation.isPending ? 'Saving...' : '💾 Save Global Settings'}
        </button>
      </div>

      {/* Toolbar */}
      <div className="scanner-toolbar">
        <div className="scanner-search-box">
          <span className="scanner-search-icon">🔍</span>
          <input type="text" placeholder="Search scanners..." value={search} onChange={e => setSearch(e.target.value)} />
        </div>
        <div className="scanner-bulk-actions">
          <span style={{ color: '#64748b', fontSize: 10, marginRight: 8 }}>Bulk:</span>
          <button className="scanner-bulk-btn" onClick={() => bulkToggle('enabled', true)}>✓ All</button>
          <button className="scanner-bulk-btn" onClick={() => bulkToggle('enabled', false)}>✗ All</button>
          <span style={{ color: '#334155', margin: '0 6px' }}>|</span>
          <button className="scanner-bulk-btn" onClick={() => bulkToggle('telegram', true)}>📱 On</button>
          <button className="scanner-bulk-btn" onClick={() => bulkToggle('telegram', false)}>📱 Off</button>
          <span style={{ color: '#334155', margin: '0 6px' }}>|</span>
          <button className="scanner-bulk-btn" style={{ borderColor: '#eab30844', color: '#eab308' }} onClick={() => bulkToggle('email', true)}>📧 On</button>
          <button className="scanner-bulk-btn" style={{ borderColor: '#eab30844', color: '#eab308' }} onClick={() => bulkToggle('email', false)}>📧 Off</button>
          <span style={{ color: '#334155', margin: '0 6px' }}>|</span>
          <button className="scanner-bulk-btn" style={{ borderColor: '#c084fc44', color: '#c084fc' }} onClick={async () => {
            const updates: Record<string, boolean> = {}
            filtered.forEach(n => updates[n] = true)
            setBotConfig(prev => ({ ...prev, ...updates }))
            await fetch('/api/system/scanner-bot/config', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(updates) }).catch(() => {})
          }}>🔍 Bot On</button>
          <button className="scanner-bulk-btn" style={{ borderColor: '#c084fc44', color: '#c084fc' }} onClick={async () => {
            const updates: Record<string, boolean> = {}
            filtered.forEach(n => updates[n] = false)
            setBotConfig(prev => ({ ...prev, ...updates }))
            await fetch('/api/system/scanner-bot/config', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(updates) }).catch(() => {})
          }}>🔍 Bot Off</button>
          <span style={{ color: '#334155', margin: '0 6px' }}>|</span>
          <button className="scanner-bulk-btn scanner-bulk-save" onClick={saveAll} disabled={!hasScannerDrafts || saveScannerMutation.isPending}>💾 Save All</button>
          <span style={{ color: '#334155', margin: '0 6px' }}>|</span>
          <button className="scanner-bulk-btn" style={{ borderColor: '#c9a84c44', color: '#c9a84c' }} onClick={() => setShowAddForm(!showAddForm)}>➕ Add Scanner</button>
        </div>
      </div>

      {/* Add Scanner Form */}
      {showAddForm && (
        <div className="scanner-add-form">
          <div className="scanner-add-header">
            <span>➕ Add New Scanner</span>
            <button onClick={() => setShowAddForm(false)} style={{ background: 'none', border: 'none', color: '#64748b', cursor: 'pointer', fontSize: 14 }}>✕</button>
          </div>
          <div className="scanner-add-body">
            <div className="scanner-add-row">
              <label>Prefix</label>
              <div className="scanner-prefix-btns">
                {['ES_', 'NQ_', 'SPY_', 'QQQ_', ''].map(p => (
                  <button key={p} className={newPrefix === p ? 'active' : ''} onClick={() => setNewPrefix(p)}>{p || 'None'}</button>
                ))}
              </div>
            </div>
            <div className="scanner-add-row">
              <label>Scanner Name</label>
              <input type="text" value={newName} onChange={e => setNewName(e.target.value.toUpperCase())} placeholder="MY_SCANNER" style={{ flex: 1 }} />
            </div>
            <div className="scanner-add-actions">
              <button className="btn" onClick={() => setShowAddForm(false)}>Cancel</button>
              <button className="btn btn-green" onClick={addScanner}>Create Scanner</button>
            </div>
          </div>
        </div>
      )}

      {/* Filter Tabs */}
      <div className="scanner-filter-tabs">
        <span style={{ color: '#64748b', fontSize: 10, marginRight: 6 }}>Group:</span>
        {['ALL', 'ES', 'NQ', 'SPY', 'QQQ', 'OTHER'].map(g => (
          <button key={g} className={`scanner-tab ${groupFilter === g ? 'active' : ''}`} onClick={() => setGroupFilter(g)}>{g}</button>
        ))}
        <span style={{ color: '#334155', margin: '0 8px' }}>|</span>
        <span style={{ color: '#64748b', fontSize: 10, marginRight: 6 }}>Owner:</span>
        {['all', 'Veera', 'Kiro'].map(o => (
          <button key={o} className={`owner-tab ${ownerFilter === o ? 'active' : ''} ${o === 'Kiro' ? 'kiro' : ''}`} onClick={() => setOwnerFilter(o)}>{o === 'all' ? 'All' : o}</button>
        ))}
      </div>

      {/* Stats Bar */}
      <div className="scanner-stats-bar">
        <div className="scanner-stat"><span className="scanner-stat-num">{names.length}</span><span className="scanner-stat-label">Total</span></div>
        <div className="scanner-stat"><span className="scanner-stat-num" style={{ color: '#22c55e' }}>{enabledCount}</span><span className="scanner-stat-label">Enabled</span></div>
        <div className="scanner-stat"><span className="scanner-stat-num" style={{ color: '#3b82f6' }}>{telegramCount}</span><span className="scanner-stat-label">Telegram</span></div>
        <div className="scanner-stat"><span className="scanner-stat-num" style={{ color: '#eab308' }}>{emailCount}</span><span className="scanner-stat-label">Email</span></div>
        <div className="scanner-stat"><span className="scanner-stat-num" style={{ color: '#c084fc' }}>{Object.values(botConfig).filter(Boolean).length}</span><span className="scanner-stat-label">Bot</span></div>
      </div>

      {/* Scanner Table */}
      <div className="scanner-table-container">
        <table className="scanner-table">
          <thead>
            <tr>
              <th style={{ width: '28%' }}>Scanner</th>
              <th style={{ width: '8%', textAlign: 'center' }}>Active</th>
              <th style={{ width: '8%', textAlign: 'center' }}>Telegram</th>
              <th style={{ width: '8%', textAlign: 'center' }}>Email</th>
              <th style={{ width: '8%', textAlign: 'center' }}>Bot</th>
              <th style={{ width: '10%', textAlign: 'center' }}>Cooldown</th>
              <th style={{ width: '10%', textAlign: 'center' }}>Owner</th>
              <th style={{ width: '14%', textAlign: 'right', paddingRight: 20 }}>Actions</th>
            </tr>
          </thead>
          <tbody>
            {filtered.map(name => {
              const s = scanners[name] || {}
              const d = drafts[name] || {}
              const group = getScannerGroup(name)
              const groupColor = getGroupColor(group)
              const enabled = d.enabled ?? s.enabled ?? true
              const telegram = d.telegram ?? s.telegram ?? false
              const email = d.email ?? s.email ?? false
              const cooldown = d.cooldown ?? s.cooldown ?? 1800
              const owner = d.owner ?? s.owner ?? 'Veera'
              const isDirty = Object.keys(d).length > 0

              return (
                <tr key={name} className={enabled ? '' : 'disabled'}>
                  <td>
                    <div className="scanner-name-cell">
                      <span className="scanner-group-badge" style={{ background: `${groupColor}22`, color: groupColor, border: `1px solid ${groupColor}44` }}>{group}</span>
                      <span className="scanner-name" title={name}>{formatScannerName(name)}</span>
                    </div>
                  </td>
                  <td className="scanner-toggle-cell">
                    <label className="toggle toggle-sm">
                      <input type="checkbox" checked={enabled} onChange={e => updateDraft(name, 'enabled', e.target.checked)} />
                      <span className="slider" />
                    </label>
                  </td>
                  <td className="scanner-toggle-cell">
                    <label className="toggle toggle-sm">
                      <input type="checkbox" checked={telegram} onChange={e => updateDraft(name, 'telegram', e.target.checked)} />
                      <span className="slider" />
                    </label>
                  </td>
                  <td className="scanner-toggle-cell">
                    <label className="toggle toggle-sm">
                      <input type="checkbox" checked={email} onChange={e => updateDraft(name, 'email', e.target.checked)} />
                      <span className="slider" />
                    </label>
                  </td>
                  <td className="scanner-toggle-cell">
                    <label className="toggle toggle-sm">
                      <input type="checkbox" checked={botConfig[name] ?? true} onChange={e => toggleBot(name, e.target.checked)} />
                      <span className="slider" style={botConfig[name] !== false ? { background: '#c084fc' } : undefined} />
                    </label>
                  </td>
                  <td className="scanner-cooldown-cell" style={{ textAlign: 'center' }}>
                    <input type="number" value={Math.round(cooldown / 60)} min={1} max={720}
                      onChange={e => updateDraft(name, 'cooldown', Number(e.target.value) * 60)} />
                    <span>min</span>
                  </td>
                  <td className="scanner-owner-cell" style={{ textAlign: 'center' }}>
                    <select value={owner} onChange={e => updateDraft(name, 'owner', e.target.value)}>
                      <option value="Veera">Veera</option>
                      <option value="Kiro">Kiro</option>
                    </select>
                  </td>
                  <td>
                    <div className="scanner-actions-cell">
                      <button className="scanner-save-btn" onClick={() => {
                        // Find the scanner_id by matching scanner_name from the API
                        fetch('/api/custom-scanners')
                          .then(r => r.json())
                          .then(d => {
                            const nameUpper = name.toUpperCase()
                            const customScanners = d.scanners || []
                            // Try multiple matching strategies (ordered by specificity)
                            const match = customScanners.find((s: any) => {
                              // 1. Exact match on scanner_name field
                              if ((s.scanner_name || '').toUpperCase() === nameUpper) return true
                              // 2. Computed name match (scanner_id + direction)
                              const sid = (s.scanner_id || '').toUpperCase()
                              const dir = (s.direction || '').toUpperCase()
                              const computed = sid.endsWith(`_${dir}`) ? sid : `${sid}_${dir}`
                              if (computed === nameUpper) return true
                              // 3. scanner_id uppercase matches the name exactly
                              if (sid === nameUpper) return true
                              return false
                            })
                            // Fallback: fuzzy match only if no exact match found
                            const finalMatch = match || customScanners.find((s: any) => {
                              const sid = (s.scanner_id || '').toUpperCase()
                              // Must match including the direction suffix to avoid CALL/PUT confusion
                              if (nameUpper.endsWith('_CALL') && sid.endsWith('_CALL') && nameUpper.includes(sid.replace(/_CALL$/, ''))) return true
                              if (nameUpper.endsWith('_PUT') && sid.endsWith('_PUT') && nameUpper.includes(sid.replace(/_PUT$/, ''))) return true
                              return false
                            })
                            if (finalMatch) {
                              setEditCustomScannerId(finalMatch.scanner_id)
                              window.scrollTo({ top: 0, behavior: 'smooth' })
                            } else {
                              // No custom rule definition — open builder in create mode pre-populated
                              let derivedId = name
                              let derivedDir = 'CALL'
                              if (nameUpper.endsWith('_CALL')) {
                                derivedId = name.replace(/_CALL$/i, '')
                                derivedDir = 'CALL'
                              } else if (nameUpper.endsWith('_PUT')) {
                                derivedId = name.replace(/_PUT$/i, '')
                                derivedDir = 'PUT'
                              }
                              let derivedSymbol = 'ES'
                              if (nameUpper.startsWith('SPX_')) derivedSymbol = 'SPX'
                              else if (nameUpper.startsWith('SPY_')) derivedSymbol = 'SPY'
                              else if (nameUpper.startsWith('NQ_')) derivedSymbol = 'NQ'
                              else if (nameUpper.startsWith('QQQ_')) derivedSymbol = 'QQQ'
                              else if (nameUpper.startsWith('VIX_')) derivedSymbol = 'VIX'
                              setPrefillScannerData({
                                scannerId: derivedId.toLowerCase().replace(/[^a-z0-9_]/g, '_'),
                                name: name,
                                direction: derivedDir,
                                symbol: derivedSymbol,
                              })
                              window.scrollTo({ top: 0, behavior: 'smooth' })
                            }
                          })
                          .catch(() => showToast('err', 'Failed to fetch scanner definitions'))
                      }} title="Edit scanner rules">✏️ Edit</button>
                      <button className={`scanner-save-btn ${isDirty ? 'dirty' : ''}`} onClick={() => saveScanner(name)} disabled={!isDirty || saveScannerMutation.isPending}>💾 Save</button>
                      <button className="scanner-delete-btn" onClick={() => handleDeleteScanner(name)} title="Delete">🗑️</button>
                    </div>
                  </td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
    </div>
  )
}
