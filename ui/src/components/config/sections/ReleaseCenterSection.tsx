/**
 * ReleaseCenterSection — Superuser-only panel in Config
 *
 * Release workflows:
 *   1. Publish Docker Image → Docker Hub
 *   2. Deploy Website/Docs → Vercel
 */

import { useEffect, useRef, useState } from 'react'
import { apiUrl } from '../../../config'
import type { ConfigSectionProps } from './types'

const S = {
  bg:     '#070e1a',
  panel:  '#0b1120',
  border: '#1e293b',
  gold:   '#c9a84c',
  goldLt: '#e2c87a',
  green:  '#22c55e',
  red:    '#ef4444',
  blue:   '#60a5fa',
  purple: '#a78bfa',
  txt:    '#e2e8f0',
  muted:  '#94a3b8',
  dim:    '#475569',
  mono:   "'JetBrains Mono','SF Mono','Fira Code',monospace",
}

function getSession(): { username: string; role: string; token: string } {
  try {
    const token = localStorage.getItem('intellect_auth_token') ?? ''
    if (!token) return { username: '', role: '', token: '' }
    const p = JSON.parse(atob(token))
    return { username: p.sub ?? '', role: p.role ?? '', token }
  } catch { return { username: '', role: '', token: '' } }
}

function LogTerminal({ lines, running, success, done }: {
  lines: string[]; running: boolean; success: boolean; done: boolean
}) {
  const endRef = useRef<HTMLDivElement>(null)
  useEffect(() => { endRef.current?.scrollIntoView({ behavior: 'smooth' }) }, [lines.length])
  if (lines.length === 0 && !running) return null
  return (
    <div style={{ marginTop: 14, background: '#020810', border: `1px solid ${done ? (success ? 'rgba(34,197,94,0.4)' : 'rgba(239,68,68,0.4)') : S.border}`, borderRadius: 10, overflow: 'hidden' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '8px 14px', background: '#0b1120', borderBottom: `1px solid ${S.border}` }}>
        <div style={{ display: 'flex', gap: 5 }}>
          <span style={{ width: 10, height: 10, borderRadius: '50%', background: '#ef4444', display: 'block' }} />
          <span style={{ width: 10, height: 10, borderRadius: '50%', background: '#eab308', display: 'block' }} />
          <span style={{ width: 10, height: 10, borderRadius: '50%', background: '#22c55e', display: 'block' }} />
        </div>
        <span style={{ fontSize: 10, color: S.dim, fontFamily: S.mono, marginLeft: 4 }}>
          {running ? '⏳ Running…' : done ? (success ? '✓ Complete' : '✗ Failed') : 'Output'}
        </span>
        {running && <span style={{ marginLeft: 'auto', width: 8, height: 8, borderRadius: '50%', background: S.green, animation: 'pulse 1.2s ease-in-out infinite' }} />}
        {done && !running && <span style={{ marginLeft: 'auto', fontSize: 10, fontWeight: 700, color: success ? S.green : S.red }}>{success ? '✓ SUCCESS' : '✗ FAILED'}</span>}
      </div>
      <div style={{ padding: '10px 14px', maxHeight: 280, overflowY: 'auto', fontFamily: S.mono, fontSize: 11, lineHeight: 1.7 }}>
        {lines.map((line, i) => {
          const isOk  = line.includes('[OK]') || line.includes('✓') || line.includes('DONE')
          const isErr = line.includes('[ERROR]') || line.includes('FAILED') || line.includes('Error')
          const isWarn = line.includes('[WARN]')
          const isUrl = line.trim().startsWith('https://')
          const color = isErr ? '#f87171' : isOk ? '#86efac' : isWarn ? '#fde68a' : isUrl ? '#93c5fd' : '#64748b'
          return (
            <div key={i} style={{ color, wordBreak: 'break-all' }}>
              {isUrl
                ? <a href={line.trim()} target="_blank" rel="noopener noreferrer" style={{ color: S.gold, textDecoration: 'underline' }}>{line.trim()}</a>
                : line || '\u00a0'}
            </div>
          )
        })}
        <div ref={endRef} />
      </div>
    </div>
  )
}

function ReleaseCard({ icon, title, subtitle, accent, children }: {
  icon: string; title: string; subtitle: string; accent: string; children: React.ReactNode
}) {
  return (
    <div style={{ background: S.panel, border: `1px solid ${S.border}`, borderRadius: 12, overflow: 'hidden' }}>
      <div style={{ padding: '16px 20px', borderBottom: `1px solid ${S.border}`, display: 'flex', alignItems: 'center', gap: 12, background: `linear-gradient(135deg, ${accent}08 0%, transparent 100%)` }}>
        <div style={{ width: 40, height: 40, borderRadius: 10, flexShrink: 0, background: `${accent}15`, border: `1px solid ${accent}35`, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 20 }}>{icon}</div>
        <div>
          <div style={{ fontSize: 14, fontWeight: 700, color: S.txt }}>{title}</div>
          <div style={{ fontSize: 11, color: S.dim, marginTop: 2 }}>{subtitle}</div>
        </div>
      </div>
      <div style={{ padding: '18px 20px' }}>{children}</div>
    </div>
  )
}

function Btn({ children, onClick, disabled, tone = 'gold', size = 'md' }: {
  children: React.ReactNode; onClick: () => void; disabled?: boolean
  tone?: 'gold' | 'green' | 'blue' | 'purple' | 'red'; size?: 'sm' | 'md'
}) {
  const colors: Record<string, [string, string]> = {
    gold:   [S.gold,   'rgba(201,168,76,0.15)'],
    green:  [S.green,  'rgba(34,197,94,0.12)'],
    blue:   [S.blue,   'rgba(96,165,250,0.12)'],
    purple: [S.purple, 'rgba(167,139,250,0.12)'],
    red:    [S.red,    'rgba(239,68,68,0.12)'],
  }
  const [col, bg] = colors[tone]
  return (
    <button onClick={onClick} disabled={disabled} style={{
      display: 'inline-flex', alignItems: 'center', gap: 6,
      padding: size === 'sm' ? '6px 12px' : '9px 18px',
      borderRadius: 8, cursor: disabled ? 'not-allowed' : 'pointer',
      background: disabled ? 'rgba(255,255,255,0.04)' : bg,
      border: `1px solid ${disabled ? S.border : col + '55'}`,
      color: disabled ? S.dim : col,
      fontSize: size === 'sm' ? 11 : 12, fontWeight: 700, fontFamily: 'inherit',
      opacity: disabled ? 0.5 : 1, transition: 'all 0.15s ease',
    }}>{children}</button>
  )
}

function SpinnerIcon() {
  return (
    <svg width={11} height={11} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5}
      style={{ animation: 'spin 0.7s linear infinite', display: 'inline-block' }}>
      <path d="M21 12a9 9 0 1 1-6.219-8.56"/>
    </svg>
  )
}

function bumpVersionDisplay(current: string, bump: 'patch' | 'minor' | 'major'): string {
  try {
    const clean = current.replace(/^v/, '')
    const [major, minor, patch] = clean.split('.').map(Number)
    if (bump === 'patch') return `v${major}.${minor}.${patch + 1}`
    if (bump === 'minor') return `v${major}.${minor + 1}.0`
    return `v${major + 1}.0.0`
  } catch { return '?' }
}

export function ReleaseCenterSection({ showToast }: ConfigSectionProps) {
  const session = getSession()

  const [status, setStatus] = useState<{
    current_version: string; vercel_available: boolean; docker_available: boolean
  } | null>(null)

  useEffect(() => {
    fetch(apiUrl('/api/system/release/status'))
      .then(r => r.json()).then(d => setStatus(d.data)).catch(() => {})
  }, [])

  // Docker publish state
  const [dockerBump, setDockerBump] = useState<'patch' | 'minor' | 'major'>('patch')
  const [dockerRunning, setDockerRunning] = useState(false)
  const [dockerLines, setDockerLines] = useState<string[]>([])
  const [dockerDone, setDockerDone] = useState(false)
  const [dockerSuccess, setDockerSuccess] = useState(false)
  const dockerPollRef = useRef<ReturnType<typeof setInterval> | null>(null)

  // Web publish state
  const [webTarget, setWebTarget] = useState<'both' | 'website' | 'docs'>('both')
  const [webProd, setWebProd] = useState(true)
  const [webRunning, setWebRunning] = useState(false)
  const [webLines, setWebLines] = useState<string[]>([])
  const [webDone, setWebDone] = useState(false)
  const [webSuccess, setWebSuccess] = useState(false)
  const [webUrls, setWebUrls] = useState<string[]>([])
  const webPollRef = useRef<ReturnType<typeof setInterval> | null>(null)

  useEffect(() => () => {
    if (dockerPollRef.current) clearInterval(dockerPollRef.current)
    if (webPollRef.current) clearInterval(webPollRef.current)
  }, [])

  function pollDockerLog() {
    let _polls = 0
    const _maxPolls = 600  // 15 minutes at 1.5s interval — fail-safe if server dies mid-publish
    dockerPollRef.current = setInterval(async () => {
      _polls++
      if (_polls > _maxPolls) {
        setDockerRunning(false); setDockerDone(true); setDockerSuccess(false)
        setDockerLines(l => [...l, '[Release Center] TIMEOUT — no completion signal after 15 minutes. Check server logs.'])
        if (dockerPollRef.current) clearInterval(dockerPollRef.current)
        showToast('err', 'Docker publish timed out — check server logs')
        return
      }
      try {
        const r = await fetch(apiUrl('/api/system/release/docker-log'))
        const d = await r.json()
        setDockerLines(d.data.lines ?? [])
        setDockerRunning(d.data.running)
        if (d.data.done) {
          setDockerDone(true); setDockerSuccess(d.data.success); setDockerRunning(false)
          if (dockerPollRef.current) clearInterval(dockerPollRef.current)
          showToast(d.data.success ? 'ok' : 'err', d.data.success ? 'Docker image published ✓' : 'Docker publish failed — check log')
          // Refresh version display so header shows the newly published version
          if (d.data.success) {
            fetch(apiUrl('/api/system/release/status'))
              .then(r => r.json()).then(d => setStatus(d.data)).catch(() => {})
          }
        }
      } catch { /* ignore transient errors */ }
    }, 1500)
  }

  function pollWebLog() {
    webPollRef.current = setInterval(async () => {
      try {
        const r = await fetch(apiUrl('/api/system/release/web-log'))
        const d = await r.json()
        setWebLines(d.data.lines ?? []); setWebRunning(d.data.running); setWebUrls(d.data.urls ?? [])
        if (d.data.done) {
          setWebDone(true); setWebSuccess(d.data.success); setWebRunning(false)
          if (webPollRef.current) clearInterval(webPollRef.current)
          showToast(d.data.success ? 'ok' : 'err', d.data.success ? 'Vercel deploy complete ✓' : 'Vercel deploy failed')
        }
      } catch { /* ignore */ }
    }, 1500)
  }

  async function startDockerPublish() {
    if (!window.confirm(
      `Publish Docker image (--${dockerBump}) to Docker Hub?\n\n` +
      `Builds frontend + Docker image → pushes intellectfinlab/intellect-finlab:latest\n\n` +
      `Users will see the update banner. Continue?`
    )) return
    setDockerRunning(true); setDockerDone(false); setDockerSuccess(false)
    setDockerLines([`[Release Center] Starting Docker publish --${dockerBump}…`])
    try {
      const r = await fetch(apiUrl('/api/system/release/publish-docker'), {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ bump: dockerBump, registry: 'dockerhub', token: session.token }),
      })
      const d = await r.json()
      if (!r.ok) { showToast('err', d.detail || 'Failed'); setDockerRunning(false); return }
      pollDockerLog()
    } catch { showToast('err', 'Cannot reach server'); setDockerRunning(false) }
  }

  async function startWebPublish() {
    const targetLabel = webTarget === 'both' ? 'Website + Docs' : webTarget === 'website' ? 'Website' : 'Docs'
    const modeLabel = webProd ? 'PRODUCTION' : 'Preview'
    if (!window.confirm(`Deploy ${targetLabel} to Vercel (${modeLabel})?\n\n${webProd ? '⚠️ Updates the live public website.\n\n' : ''}Continue?`)) return
    setWebRunning(true); setWebDone(false); setWebSuccess(false); setWebUrls([])
    setWebLines([`[Release Center] Starting Vercel deploy — ${targetLabel} (${modeLabel})…`])
    try {
      const r = await fetch(apiUrl('/api/system/release/publish-web'), {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ target: webTarget, prod: webProd, token: session.token }),
      })
      const d = await r.json()
      if (!r.ok) { showToast('err', d.detail || 'Failed'); setWebRunning(false); return }
      pollWebLog()
    } catch { showToast('err', 'Cannot reach server'); setWebRunning(false) }
  }

  if (session.role !== 'superuser') {
    return <div style={{ padding: 24, color: S.dim, fontSize: 13 }}><span style={{ color: S.red }}>⚠</span> Access denied — superuser only.</div>
  }

  function ChipSelect<T extends string>({ value, options, onChange, disabled }: {
    value: T; options: { value: T; label: string }[]; onChange: (v: T) => void; disabled?: boolean
  }) {
    return (
      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
        {options.map(o => (
          <button key={o.value} onClick={() => !disabled && onChange(o.value)} disabled={disabled} style={{
            padding: '5px 12px', borderRadius: 6, fontSize: 11, fontWeight: 700,
            cursor: disabled ? 'not-allowed' : 'pointer',
            background: value === o.value ? 'rgba(201,168,76,0.15)' : 'rgba(255,255,255,0.03)',
            border: `1px solid ${value === o.value ? 'rgba(201,168,76,0.5)' : S.border}`,
            color: value === o.value ? S.gold : S.dim, fontFamily: 'inherit', transition: 'all 0.15s',
          }}>{o.label}</button>
        ))}
      </div>
    )
  }

  return (
    <div>
      {/* Header */}
      <div style={{ background: 'linear-gradient(135deg, rgba(201,168,76,0.08) 0%, rgba(201,168,76,0.03) 100%)', border: '1px solid rgba(201,168,76,0.2)', borderRadius: 12, padding: '16px 20px', marginBottom: 20, display: 'flex', alignItems: 'center', gap: 14 }}>
        <div style={{ fontSize: 28 }}>🚀</div>
        <div>
          <div style={{ fontSize: 14, fontWeight: 800, color: S.gold, letterSpacing: '0.5px' }}>Release Center</div>
          <div style={{ fontSize: 12, color: S.dim, marginTop: 3 }}>Publish Docker image to Docker Hub · Deploy Website &amp; Docs to Vercel</div>
        </div>
        {status && (
          <div style={{ marginLeft: 'auto', textAlign: 'right', background: 'rgba(201,168,76,0.08)', border: '1px solid rgba(201,168,76,0.2)', borderRadius: 8, padding: '6px 12px' }}>
            <div style={{ fontSize: 9, color: S.dim, letterSpacing: '1.5px', textTransform: 'uppercase', marginBottom: 2 }}>Current Version</div>
            <div style={{ fontSize: 16, fontWeight: 800, color: S.gold, fontFamily: S.mono }}>{status.current_version}</div>
          </div>
        )}
      </div>

      {status && (!status.docker_available || !status.vercel_available) && (
        <div style={{ background: 'rgba(234,179,8,0.08)', border: '1px solid rgba(234,179,8,0.25)', borderRadius: 8, padding: '10px 14px', marginBottom: 16, fontSize: 12, color: '#fde68a' }}>
          {!status.docker_available && <div>⚠️ Docker CLI not found — Docker publish requires Docker Desktop running</div>}
          {!status.vercel_available && <div>⚠️ Vercel CLI not found — run <code style={{ fontFamily: S.mono }}>npm i -g vercel</code> then <code style={{ fontFamily: S.mono }}>vercel login</code></div>}
        </div>
      )}

      <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>

        {/* Docker Hub */}
        <ReleaseCard icon="🐳" title="Publish to Docker Hub" subtitle="Build frontend + Docker image · push intellectfinlab/intellect-finlab:latest" accent={S.blue}>
          <div style={{ marginBottom: 14 }}>
            <div style={{ fontSize: 11, fontWeight: 700, color: S.dim, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 8 }}>Version Bump</div>
            <ChipSelect value={dockerBump} onChange={setDockerBump} disabled={dockerRunning} options={[
              { value: 'patch', label: 'Patch (bug fixes)' },
              { value: 'minor', label: 'Minor (new features)' },
              { value: 'major', label: 'Major (breaking changes)' },
            ]} />
            {status?.current_version && (
              <div style={{ marginTop: 8, fontSize: 11, color: S.dim, fontFamily: S.mono }}>
                {status.current_version} → <span style={{ color: S.gold }}>{bumpVersionDisplay(status.current_version, dockerBump)}</span>
              </div>
            )}
          </div>

          <div style={{ marginBottom: 14 }}>
            <div style={{ fontSize: 11, color: S.muted, padding: '6px 12px', background: 'rgba(96,165,250,0.08)', border: '1px solid rgba(96,165,250,0.2)', borderRadius: 6 }}>
              🐳 Docker Hub — <span style={{ fontFamily: S.mono, fontSize: 10 }}>intellectfinlab/intellect-finlab</span>
              <span style={{ marginLeft: 8, fontSize: 10, color: S.dim }}>Public · users pull with no login</span>
            </div>
          </div>

          <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
            <Btn tone="blue" onClick={startDockerPublish} disabled={dockerRunning || !status?.docker_available}>
              {dockerRunning ? <><SpinnerIcon /> Building &amp; Pushing…</> : <>🐳 Build &amp; Publish Docker</>}
            </Btn>
            {dockerDone && <Btn tone="green" size="sm" onClick={() => { setDockerLines([]); setDockerDone(false) }}>Clear</Btn>}
            <div style={{ fontSize: 11, color: S.dim, marginLeft: 'auto' }}>
              Runs: <code style={{ fontFamily: S.mono, fontSize: 10 }}>docker/docker-publish.sh --{dockerBump} --dockerhub</code>
            </div>
          </div>
          <LogTerminal lines={dockerLines} running={dockerRunning} success={dockerSuccess} done={dockerDone} />
        </ReleaseCard>

        {/* Vercel */}
        <ReleaseCard icon="▲" title="Deploy to Vercel" subtitle="Publish Intellect Website and/or Documentation to Vercel" accent={S.purple}>
          <div style={{ marginBottom: 14, display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div>
              <div style={{ fontSize: 11, fontWeight: 700, color: S.dim, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 8 }}>Deploy Target</div>
              <ChipSelect value={webTarget} onChange={setWebTarget} disabled={webRunning} options={[
                { value: 'both',    label: '🌐 Website + 📚 Docs' },
                { value: 'website', label: '🌐 Website only' },
                { value: 'docs',    label: '📚 Docs only' },
              ]} />
            </div>
            <div>
              <div style={{ fontSize: 11, fontWeight: 700, color: S.dim, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 8 }}>Environment</div>
              <ChipSelect value={webProd ? 'prod' : 'preview'} onChange={v => setWebProd(v === 'prod')} disabled={webRunning} options={[
                { value: 'prod',    label: '🚀 Production (live public)' },
                { value: 'preview', label: '🔍 Preview (test URL)' },
              ]} />
            </div>
          </div>

          <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
            <Btn tone="purple" onClick={startWebPublish} disabled={webRunning || !status?.vercel_available}>
              {webRunning ? <><SpinnerIcon /> Deploying…</> : <>▲ Deploy to Vercel</>}
            </Btn>
            {webDone && <Btn tone="green" size="sm" onClick={() => { setWebLines([]); setWebDone(false); setWebUrls([]) }}>Clear</Btn>}
            <div style={{ fontSize: 11, color: S.dim, marginLeft: 'auto' }}>
              Runs: <code style={{ fontFamily: S.mono, fontSize: 10 }}>scripts/publish-web.sh{webProd ? ' --prod' : ''}{webTarget !== 'both' ? ` --${webTarget}` : ''}</code>
            </div>
          </div>

          {webUrls.length > 0 && webDone && (
            <div style={{ marginTop: 12, display: 'flex', flexDirection: 'column', gap: 6 }}>
              {webUrls.map((url, i) => (
                <a key={i} href={url} target="_blank" rel="noopener noreferrer" style={{ display: 'inline-flex', alignItems: 'center', gap: 6, padding: '7px 12px', borderRadius: 7, background: 'rgba(167,139,250,0.08)', border: '1px solid rgba(167,139,250,0.3)', color: S.purple, fontSize: 11, fontFamily: S.mono, textDecoration: 'none' }}>
                  <svg width={10} height={10} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/></svg>
                  {url}
                </a>
              ))}
            </div>
          )}
          <LogTerminal lines={webLines} running={webRunning} success={webSuccess} done={webDone} />
        </ReleaseCard>

      </div>

      <div style={{ marginTop: 16, padding: '10px 14px', background: 'rgba(255,255,255,0.02)', borderRadius: 8, fontSize: 11, color: S.dim, lineHeight: 1.6 }}>
        🔒 <strong style={{ color: S.muted }}>Superuser only.</strong>{' '}
        Docker publish updates the image on Docker Hub — users see the update banner on next login.
        Vercel deploy updates the live public website/docs instantly.
      </div>
    </div>
  )
}
