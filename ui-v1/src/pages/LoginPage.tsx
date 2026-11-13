/**
 * LoginPage — Intellect FinLab
 *
 * The approved design: full-screen dark with particle network + orbs,
 * centered glass card, animated logo bars, live market status, gold CTA.
 * Refined from v2: better card proportions, tighter spacing, sharper inputs,
 * IBKR hint, card shake on error.
 */

import { useEffect, useRef, useState } from 'react'

export type Environment = 'paper' | 'live'

interface LoginPageProps {
  onLogin: (token: string, username: string, env: Environment, telegramSetupNeeded?: boolean) => void
  version?: string
}

// ── Color tokens ──────────────────────────────────────────────────────────────
const C = {
  bg:      '#060d18',
  panel:   'rgba(11,18,32,0.88)',
  border:  'rgba(201,168,76,0.22)',
  gold:    '#c9a84c',
  goldLt:  '#e2c87a',
  green:   '#22c55e',
  red:     '#ef4444',
  txt:     '#e2e8f0',
  muted:   '#94a3b8',
  dim:     '#4a5568',
  dimmer:  '#2d3748',
  font:    "'Inter',ui-sans-serif,system-ui,-apple-system,sans-serif",
  mono:    "'JetBrains Mono','SF Mono','Fira Code','Consolas',monospace",
}

// ── Particle canvas ───────────────────────────────────────────────────────────
function ParticleCanvas() {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const canvas = ref.current
    if (!canvas) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    canvas.width  = window.innerWidth
    canvas.height = window.innerHeight

    type P = { x:number; y:number; vx:number; vy:number; r:number; a:number; col:string }
    const COLS = ['#c9a84c','#22c55e','#ef4444','#94a3b8']
    const pts: P[] = Array.from({length:72}, () => ({
      x:  Math.random() * canvas.width,
      y:  Math.random() * canvas.height,
      vx: (Math.random() - 0.5) * 0.25,
      vy: (Math.random() - 0.5) * 0.25,
      r:  Math.random() * 1.4 + 0.3,
      a:  Math.random() * 0.35 + 0.05,
      col: COLS[Math.floor(Math.random() * COLS.length)],
    }))

    let raf: number
    function draw() {
      if (!ctx || !canvas) return
      ctx.clearRect(0, 0, canvas.width, canvas.height)
      for (let i = 0; i < pts.length; i++) {
        for (let j = i + 1; j < pts.length; j++) {
          const dx = pts[i].x - pts[j].x, dy = pts[i].y - pts[j].y
          const d  = Math.sqrt(dx*dx + dy*dy)
          if (d < 110) {
            ctx.beginPath()
            ctx.moveTo(pts[i].x, pts[i].y)
            ctx.lineTo(pts[j].x, pts[j].y)
            ctx.strokeStyle = `rgba(201,168,76,${0.025*(1-d/110)})`
            ctx.lineWidth = 0.5
            ctx.stroke()
          }
        }
        const p = pts[i]
        p.x += p.vx; p.y += p.vy
        if (p.x < 0) p.x = canvas.width
        if (p.x > canvas.width) p.x = 0
        if (p.y < 0) p.y = canvas.height
        if (p.y > canvas.height) p.y = 0
        ctx.beginPath()
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2)
        ctx.fillStyle = p.col + Math.floor(p.a * 255).toString(16).padStart(2,'0')
        ctx.fill()
      }
      raf = requestAnimationFrame(draw)
    }
    draw()
    const resize = () => { canvas.width = window.innerWidth; canvas.height = window.innerHeight }
    window.addEventListener('resize', resize)
    return () => { cancelAnimationFrame(raf); window.removeEventListener('resize', resize) }
  }, [])
  return <canvas ref={ref} style={{ position:'fixed', inset:0, zIndex:0, pointerEvents:'none' }} />
}

// ── Live market clock ─────────────────────────────────────────────────────────
function useMarketClock() {
  const [s, setS] = useState({ time:'', status:'', col: C.dim })
  useEffect(() => {
    function tick() {
      const et   = new Date(new Date().toLocaleString('en-US',{timeZone:'America/New_York'}))
      const h = et.getHours(), m = et.getMinutes(), sec = et.getSeconds()
      const pad  = (n:number) => String(n).padStart(2,'0')
      const ampm = h >= 12 ? 'PM' : 'AM'
      const time = `${pad(h%12||12)}:${pad(m)}:${pad(sec)} ${ampm} ET`
      const day  = et.getDay(), mins = h*60+m
      const [status, col] =
        (day===0||day===6)             ? ['WEEKEND',    C.dimmer] :
        (mins>=570&&mins<960)          ? ['MARKET OPEN',C.green]  :
        (mins>=240&&mins<570)          ? ['PRE-MARKET', '#f59e0b']:
        (mins>=960&&mins<1200)         ? ['AFTER-HOURS','#f59e0b']:
                                         ['MARKET CLOSED',C.dimmer]
      setS({ time, status, col })
    }
    tick()
    const id = setInterval(tick, 1000)
    return () => clearInterval(id)
  }, [])
  return s
}

// The top "ticker tape" was removed 2026-10-31: it showed made-up market moves
// (random percentages on every load) and rendered as one character per symbol.
// A trading app's login page must not display invented prices.

/** Footer label for the version the backend reports; empty while unknown. */
export function formatVersionLabel(version: string | null | undefined): string {
  const v = (version ?? '').trim()
  if (!v) return ''
  return v.startsWith('v') ? v : `v${v}`
}

// ── Main ──────────────────────────────────────────────────────────────────────
export function LoginPage({ onLogin, version }: LoginPageProps) {
  const versionLabel = formatVersionLabel(version)
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [env, setEnv]           = useState<Environment>('paper')
  const [loading, setLoading]   = useState(false)
  const [error, setError]       = useState('')
  const [showPwd, setShowPwd]   = useState(false)
  const [fadeOut, setFadeOut]   = useState(false)
  const [shake, setShake]       = useState(false)
  const [ready, setReady]       = useState(false)
  // TWS port availability — null = probing, true = open, false = closed
  const [twsStatus, setTwsStatus] = useState<{ paper: boolean | null; live: boolean | null }>({
    paper: null, live: null,
  })
  const [twsDetecting, setTwsDetecting] = useState(true)   // true while probe in flight
  const [twsNeitherOpen, setTwsNeitherOpen] = useState(false) // both ports closed
  const [backendOffline, setBackendOffline] = useState(false) // backend not reachable
  const [reconnecting, setReconnecting] = useState(false)     // backend offline → polling
  const [reconnectAttempt, setReconnectAttempt] = useState(0) // retry counter
  const [userPickedEnv, setUserPickedEnv] = useState(false)
  // ── Environment transition state ─────────────────────────────────
  // Tracks when TWS switches from one env to another (paper→live or live→paper)
  const [envTransition, setEnvTransition] = useState<{
    active: boolean
    from: Environment | null
    to: Environment | null
    phase: 'detecting' | 'connecting' | 'ready'
  }>({ active: false, from: null, to: null, phase: 'detecting' })
  const prevTwsRef = useRef<{ paper: boolean | null; live: boolean | null }>({ paper: null, live: null })
  const transitionTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const usernameRef = useRef<HTMLInputElement>(null)
  const clock       = useMarketClock()
  const retryTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const retryScheduledRef = useRef(false)

  // ── Probe backend + TWS, update state ────────────────────────────
  const probe = async (isRetry = false) => {
    try {
      const [metaRes, twsRes] = await Promise.all([
        fetch('/api/config/meta', { signal: AbortSignal.timeout(4000) }).then(r => r.json()).catch(() => null),
        fetch('/api/auth/tws-status', { signal: AbortSignal.timeout(4000) }).then(r => r.json()).catch(() => 'offline'),
      ])

      // Backend is back
      if (isRetry) {
        retryScheduledRef.current = false
        setReconnecting(false)
        setBackendOffline(false)
        setReconnectAttempt(0)
        // If we're in env transition and backend came back, advance to 'connecting'
        if (envTransition.active && envTransition.phase === 'detecting') {
          setEnvTransition(t => ({ ...t, phase: 'connecting' }))
          if (transitionTimerRef.current) clearTimeout(transitionTimerRef.current)
          transitionTimerRef.current = setTimeout(() => {
            setEnvTransition(t => ({ ...t, phase: 'ready' }))
            setTimeout(() => setEnvTransition({ active: false, from: null, to: null, phase: 'detecting' }), 1500)
          }, 2500)
        }
      }
      setTwsDetecting(false)

      if (twsRes === 'offline' || !twsRes) {
        // tws-status fetch threw → backend is genuinely unreachable
        setBackendOffline(true)
        scheduleRetry()
        return
      }

      if (!userPickedEnv) {
        const active = metaRes?.data?.active_environment || metaRes?.data?.environment
        if (active === 'live' || active === 'paper') setEnv(active as Environment)
      }

      if (twsRes?.data) {
        const paperOpen = twsRes.data.paper ?? false
        const liveOpen  = twsRes.data.live  ?? false
        const prev = prevTwsRef.current

        // ── Detect environment transition ──────────────────────────
        // Transition: previously one env was open, now either:
        //   a) both closed (mid-switch), or
        //   b) the other env just came online
        const hadPaper = prev.paper === true
        const hadLive  = prev.live === true
        const hadEither = hadPaper || hadLive

        if (hadEither && !envTransition.active) {
          // Case: was paper, now neither → switching to live (or vice versa)
          if (hadPaper && !paperOpen && !liveOpen) {
            setEnvTransition({ active: true, from: 'paper', to: 'live', phase: 'detecting' })
          } else if (hadLive && !liveOpen && !paperOpen) {
            setEnvTransition({ active: true, from: 'live', to: 'paper', phase: 'detecting' })
          }
          // Case: was paper, now live is open → direct switch detected
          else if (hadPaper && !paperOpen && liveOpen) {
            setEnvTransition({ active: true, from: 'paper', to: 'live', phase: 'connecting' })
            if (transitionTimerRef.current) clearTimeout(transitionTimerRef.current)
            transitionTimerRef.current = setTimeout(() => {
              setEnvTransition(t => ({ ...t, phase: 'ready' }))
              setTimeout(() => setEnvTransition({ active: false, from: null, to: null, phase: 'detecting' }), 1500)
            }, 2000)
          }
          else if (hadLive && !liveOpen && paperOpen) {
            setEnvTransition({ active: true, from: 'live', to: 'paper', phase: 'connecting' })
            if (transitionTimerRef.current) clearTimeout(transitionTimerRef.current)
            transitionTimerRef.current = setTimeout(() => {
              setEnvTransition(t => ({ ...t, phase: 'ready' }))
              setTimeout(() => setEnvTransition({ active: false, from: null, to: null, phase: 'detecting' }), 1500)
            }, 2000)
          }
        }
        // During active transition: new env came online → advance to 'connecting' then 'ready'
        else if (envTransition.active && envTransition.phase === 'detecting') {
          const targetUp = envTransition.to === 'live' ? liveOpen : paperOpen
          if (targetUp) {
            setEnvTransition(t => ({ ...t, phase: 'connecting' }))
            if (transitionTimerRef.current) clearTimeout(transitionTimerRef.current)
            transitionTimerRef.current = setTimeout(() => {
              setEnvTransition(t => ({ ...t, phase: 'ready' }))
              setTimeout(() => setEnvTransition({ active: false, from: null, to: null, phase: 'detecting' }), 1500)
            }, 2000)
          }
        }

        // Update previous TWS ref (only after first successful probe)
        prevTwsRef.current = { paper: paperOpen, live: liveOpen }

        setTwsStatus({ paper: paperOpen, live: liveOpen })
        setTwsNeitherOpen(!paperOpen && !liveOpen && !envTransition.active)

        if (!userPickedEnv) {
          if (paperOpen && !liveOpen) setEnv('paper')
          if (liveOpen  && !paperOpen) setEnv('live')
        }
      }
    } catch {
      if (!isRetry) {
        setBackendOffline(true)
        setTwsDetecting(false)
      }
      scheduleRetry()
    }
  }

  const scheduleRetry = () => {
    if (retryScheduledRef.current) return  // don't double-schedule
    retryScheduledRef.current = true

    // If we previously had a TWS status and the backend just went down,
    // this is likely an environment switch (backend restarts on port change)
    const prev = prevTwsRef.current
    if ((prev.paper === true || prev.live === true) && !envTransition.active) {
      const from: Environment = prev.live ? 'live' : 'paper'
      const to: Environment = from === 'paper' ? 'live' : 'paper'
      setEnvTransition({ active: true, from, to, phase: 'detecting' })
    }

    setReconnecting(true)
    setBackendOffline(true)
    setReconnectAttempt(n => n + 1)
    retryTimerRef.current = setTimeout(() => {
      retryScheduledRef.current = false
      probe(true)
    }, 3000)
  }

  // ── Continuous polling during environment transition ─────────────
  useEffect(() => {
    if (!envTransition.active || envTransition.phase === 'ready') return
    const interval = setInterval(() => { probe(false) }, 2500)
    return () => clearInterval(interval)
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [envTransition.active, envTransition.phase])

  // ── Cleanup transition timer on unmount ─────────────────────────
  useEffect(() => {
    return () => {
      if (transitionTimerRef.current) clearTimeout(transitionTimerRef.current)
    }
  }, [])

  useEffect(() => {
    const t = setTimeout(() => { setReady(true); usernameRef.current?.focus() }, 120)
    if (typeof window !== 'undefined' && !window.location.pathname.includes('login')) {
      window.history.replaceState(null, '', '/login')
    }

    probe(false).catch(() => { setBackendOffline(true); setTwsDetecting(false); scheduleRetry() })

    return () => {
      clearTimeout(t)
      if (retryTimerRef.current) clearTimeout(retryTimerRef.current)
    }
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!username.trim() || !password || loading) return
    setLoading(true); setError('')
    try {
      const r = await fetch('/api/auth/login', {
        method:'POST', headers:{'Content-Type':'application/json'},
        body: JSON.stringify({ username:username.trim(), password, environment:env }),
      })
      const d = await r.json()
      if (!r.ok || !d.token) {
        setShake(true); setError(d.detail||d.message||'Invalid username or password')
        setTimeout(()=>setShake(false), 500); setLoading(false); return
      }
      // Success — environment is now set in config.db
      setFadeOut(true)
      setTimeout(() => onLogin(d.token, d.display_name || d.username, env, d.telegram_setup_needed), 520)
    } catch {
      setShake(true); setError('Cannot reach server. Check the application is running.')
      setTimeout(()=>setShake(false), 500); setLoading(false)
    }
  }

  // Login only requires backend reachability — broker status is informational, not a gate.
  // Users can log in even if TWS is offline (they can use Tastytrade/Tradier or just view data).
  const canSubmit = !!username.trim() && !!password && !loading && !fadeOut && !backendOffline

  return (
    <div style={{
      position:'fixed', inset:0, zIndex:9999,
      background:`radial-gradient(ellipse at 40% 0%, #0d1e35 0%, #0f172a 45%, #080f1a 100%)`,
      display:'flex', flexDirection:'column', alignItems:'center', justifyContent:'center',
      fontFamily: C.font, color: C.txt,
      opacity: fadeOut ? 0 : ready ? 1 : 0,
      transition: fadeOut ? 'opacity 0.5s ease' : 'opacity 0.35s ease',
      overflow:'hidden',
    }}>

      <style>{`
        @import url('https://fonts.googleapis.com/css2?family=Inter:wght@300;400;500;600;700;800;900&family=JetBrains+Mono:wght@400;500;700&display=swap');
        *{box-sizing:border-box}
        @keyframes shake{0%,100%{transform:translateX(0)}15%{transform:translateX(-9px)}30%{transform:translateX(9px)}45%{transform:translateX(-6px)}60%{transform:translateX(6px)}75%{transform:translateX(-3px)}90%{transform:translateX(3px)}}
        @keyframes card-in{from{opacity:0;transform:translateY(28px) scale(0.97)}to{opacity:1;transform:translateY(0) scale(1)}}
        @keyframes logo-in{from{opacity:0;transform:translateY(-18px)}to{opacity:1;transform:translateY(0)}}
        @keyframes bar-g{from{height:0;opacity:0}to{height:48px;opacity:1}}
        @keyframes bar-r{from{height:0;opacity:0}to{height:34px;opacity:1}}
        @keyframes glow{0%,100%{filter:drop-shadow(0 0 7px currentColor)}50%{filter:drop-shadow(0 0 16px currentColor)}}
        @keyframes wordmark{from{opacity:0;letter-spacing:16px}to{opacity:1;letter-spacing:7px}}
        @keyframes sub-in{from{opacity:0;transform:translateY(6px)}to{opacity:1;transform:translateY(0)}}
        @keyframes rot{to{transform:rotate(360deg)}}
        @keyframes err-in{from{opacity:0;transform:translateY(-6px)}to{opacity:1;transform:translateY(0)}}
        @keyframes aurora{from{transform:rotate(0deg)}to{transform:rotate(360deg)}}
        .il-input{background:transparent;border:none;outline:none;width:100%;color:${C.txt};font-family:${C.font};font-size:14px;padding:0}
        .il-input::placeholder{color:${C.dimmer}}
        .il-input:disabled{opacity:0.4}
        .il-submit:not(:disabled):hover{background:linear-gradient(135deg,${C.goldLt} 0%,${C.gold} 100%) !important;box-shadow:0 6px 24px rgba(201,168,76,0.38) !important;transform:translateY(-1px)}
        .il-submit:not(:disabled):active{transform:translateY(0)}
        .il-submit:disabled{opacity:0.35;cursor:not-allowed}
        .il-env:not(:disabled):hover{border-color:#253444 !important}
      `}</style>

      {/* Particles */}
      <ParticleCanvas />

      {/* Grid overlay — subtle, matches app panel borders */}
      <div style={{
        position:'fixed', inset:0, zIndex:1, pointerEvents:'none',
        backgroundImage:`
          linear-gradient(rgba(31,45,61,0.45) 1px, transparent 1px),
          linear-gradient(90deg, rgba(31,45,61,0.45) 1px, transparent 1px)
        `,
        backgroundSize:'72px 72px',
        maskImage:'radial-gradient(ellipse at 50% 50%, black 30%, transparent 80%)',
        WebkitMaskImage:'radial-gradient(ellipse at 50% 50%, black 30%, transparent 80%)',
      }}/>

      {/* Orbs — app theme colors */}
      <div style={{position:'fixed',top:'-12%',left:'-6%',width:700,height:700,borderRadius:'50%',background:'radial-gradient(circle,rgba(14,42,71,0.7) 0%,transparent 68%)',filter:'blur(90px)',zIndex:1,pointerEvents:'none'}}/>
      <div style={{position:'fixed',bottom:'-8%',right:'4%',width:550,height:550,borderRadius:'50%',background:'radial-gradient(circle,rgba(20,53,37,0.55) 0%,transparent 68%)',filter:'blur(80px)',zIndex:1,pointerEvents:'none'}}/>
      <div style={{position:'fixed',top:'40%',right:'-10%',width:400,height:400,borderRadius:'50%',background:'radial-gradient(circle,rgba(201,168,76,0.05) 0%,transparent 65%)',filter:'blur(70px)',zIndex:1,pointerEvents:'none'}}/>

      {/* Giant faint watermark */}
      <div style={{position:'fixed',top:'50%',left:'50%',transform:'translate(-50%,-50%)',fontSize:200,fontWeight:900,color:'rgba(201,168,76,0.018)',letterSpacing:24,userSelect:'none',pointerEvents:'none',zIndex:0,whiteSpace:'nowrap',fontFamily:C.font}}>
        INTELLECT
      </div>


      {/* Content */}
      <div style={{ position:'relative', zIndex:5, display:'flex', flexDirection:'column', alignItems:'center', paddingTop:44 }}>

        {/* ── Logo ────────────────────────────────────────────────────────── */}
        <div style={{ marginBottom:32, textAlign:'center', animation: ready ? 'logo-in 0.65s cubic-bezier(0.22,1,0.36,1) both' : 'none' }}>
          {/* Bars */}
          <div style={{ display:'flex', alignItems:'flex-end', justifyContent:'center', gap:5, height:52, marginBottom:16 }}>
            <div style={{
              width:9, borderRadius:3,
              background:'linear-gradient(180deg,#6ee7b7 0%,#22c55e 40%,#16a34a 100%)',
              boxShadow:'0 0 18px rgba(34,197,94,0.5)',
              animation: ready ? 'bar-g 0.6s cubic-bezier(0.34,1.56,0.64,1) 0.1s both, glow 3s ease-in-out 0.9s infinite' : 'none',
            }}/>
            <div style={{
              width:9, borderRadius:3,
              background:'linear-gradient(180deg,#fca5a5 0%,#ef4444 40%,#dc2626 100%)',
              boxShadow:'0 0 18px rgba(239,68,68,0.5)',
              animation: ready ? 'bar-r 0.6s cubic-bezier(0.34,1.56,0.64,1) 0.18s both, glow 3s ease-in-out 1.3s infinite' : 'none',
            }}/>
          </div>
          {/* Wordmark */}
          <div style={{
            fontSize:42, fontWeight:900,
            fontFamily:"'Inter',ui-sans-serif,system-ui,sans-serif",
            letterSpacing: ready ? '7px' : '16px',
            opacity: ready ? 1 : 0,
            color:'transparent',
            backgroundClip:'text', WebkitBackgroundClip:'text',
            backgroundImage:'linear-gradient(135deg,#ffffff 0%,#e2e8f0 30%,#c9a84c 62%,#e8c96a 100%)',
            WebkitTextFillColor:'transparent',
            transition:'letter-spacing 0.9s cubic-bezier(0.22,1,0.36,1) 0.22s, opacity 0.5s ease 0.22s',
            lineHeight:1,
          }}>INTELLECT</div>
          <div style={{
            fontSize:11, fontWeight:700, letterSpacing:'7px',
            fontFamily:"'Inter',ui-sans-serif,system-ui,sans-serif",
            color:C.gold, marginTop:7,
            opacity: ready ? 0.9 : 0,
            transition:'opacity 0.55s ease 0.55s',
          }}>FINANCE LAB</div>
        </div>

        {/* ── Status pill ──────────────────────────────────────────────────── */}
        <div style={{
          display:'flex', alignItems:'center', gap:14,
          marginBottom:26, padding:'6px 18px',
          borderRadius:999, fontSize:10, letterSpacing:'0.8px',
          background:'rgba(255,255,255,0.025)',
          border:`1px solid rgba(255,255,255,0.055)`,
          fontFamily:C.mono,
          opacity: ready ? 1 : 0,
          transition:'opacity 0.45s ease 0.7s',
        }}>
          <span style={{display:'flex',alignItems:'center',gap:5}}>
            <span style={{
              width:6,height:6,borderRadius:'50%',flexShrink:0,
              background:clock.col, boxShadow:`0 0 5px ${clock.col}`,
            }}/>
            <span style={{color:clock.col,fontWeight:700,fontSize:9,letterSpacing:'1.5px'}}>{clock.status}</span>
          </span>
          <span style={{color:C.dimmer}}>│</span>
          <span style={{color:C.dim}}>{clock.time}</span>
          <span style={{color:C.dimmer}}>│</span>
          <span style={{color:C.gold,fontWeight:700,fontSize:9,letterSpacing:'1px'}}>🔗 IBKR DIRECT</span>
        </div>

        {/* ── Card ─────────────────────────────────────────────────────────── */}
        <div style={{
          position:'relative', width:420,
          animation: ready ? (shake ? 'shake 0.45s ease' : 'card-in 0.7s cubic-bezier(0.22,1,0.36,1) 0.12s both') : 'none',
        }}>
          {/* Rotating aurora border */}
          <div style={{position:'absolute',inset:-1,borderRadius:18,zIndex:-1,overflow:'hidden'}}>
            <div style={{
              position:'absolute',inset:-130,borderRadius:'50%',
              background:'conic-gradient(from 0deg,rgba(201,168,76,0.45),rgba(34,197,94,0.2),rgba(125,211,252,0.12),rgba(201,168,76,0.45),rgba(239,68,68,0.15),rgba(201,168,76,0.45))',
              animation:'aurora 7s linear infinite',
            }}/>
          </div>

          {/* Card body */}
          <div style={{
            background:'linear-gradient(145deg, #0d1525 0%, #0b1120 100%)',
            backdropFilter:'blur(28px)', WebkitBackdropFilter:'blur(28px)',
            border:`1px solid ${C.border}`,
            borderRadius:18, padding:'36px 36px 30px',
            boxShadow:'0 36px 72px rgba(0,0,0,0.6), 0 0 0 1px rgba(255,255,255,0.03) inset',
            overflow:'hidden', position:'relative',
          }}>

            {/* Top gold line */}
            <div style={{position:'absolute',top:0,left:'10%',right:'10%',height:1,background:`linear-gradient(90deg,transparent,${C.gold},transparent)`}}/>
            {/* Corner brackets */}
            {[
              {top:0,left:0,borderTop:`2px solid ${C.gold}`,borderLeft:`2px solid ${C.gold}`,borderRadius:'18px 0 0 0'},
              {top:0,right:0,borderTop:`2px solid ${C.gold}`,borderRight:`2px solid ${C.gold}`,borderRadius:'0 18px 0 0'},
              {bottom:0,left:0,borderBottom:`1px solid rgba(201,168,76,0.3)`,borderLeft:`1px solid rgba(201,168,76,0.3)`,borderRadius:'0 0 0 18px'},
              {bottom:0,right:0,borderBottom:`1px solid rgba(201,168,76,0.3)`,borderRight:`1px solid rgba(201,168,76,0.3)`,borderRadius:'0 0 18px 0'},
            ].map((s,i)=>(
              <div key={i} style={{position:'absolute',width:20,height:20,...s}}/>
            ))}

            {/* Header */}
            <div style={{textAlign:'center',marginBottom:28}}>
              <div style={{
                display:'inline-block',fontSize:9,fontWeight:700,letterSpacing:'3px',
                textTransform:'uppercase',color:C.gold,padding:'4px 14px',
                border:`1px solid rgba(201,168,76,0.25)`,borderRadius:999,
                background:'rgba(201,168,76,0.06)',marginBottom:10,
              }}>Secure Access</div>
              <div style={{fontSize:11,color:C.dim,letterSpacing:'0.5px'}}>
                Authenticate to access the trading terminal
              </div>
            </div>

            <form onSubmit={submit} autoComplete="off">

              {/* Username */}
              <div style={{marginBottom:18}}>
                <label style={{display:'flex',alignItems:'center',gap:5,fontSize:9,fontWeight:700,letterSpacing:'2px',color:C.dim,textTransform:'uppercase' as const,marginBottom:8}}>
                  <svg width={8} height={8} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5}><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg>
                  Username
                </label>
                <div style={{
                  background:'rgba(8,15,26,0.8)',
                  border:`1px solid ${username?'rgba(201,168,76,0.2)':'#1f2d3d'}`,
                  borderRadius:9,padding:'12px 14px',
                  transition:'border-color 0.2s',
                }}>
                  <input ref={usernameRef} className="il-input" type="text"
                    value={username} onChange={e=>{setUsername(e.target.value);setError('')}}
                    placeholder="Enter username" autoComplete="off" spellCheck={false}
                    disabled={loading||fadeOut}
                  />
                </div>
              </div>

              {/* Password */}
              <div style={{marginBottom:22}}>
                <label style={{display:'flex',alignItems:'center',gap:5,fontSize:9,fontWeight:700,letterSpacing:'2px',color:C.dim,textTransform:'uppercase' as const,marginBottom:8}}>
                  <svg width={8} height={8} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5}><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>
                  Password
                </label>
                <div style={{
                  background:'rgba(8,15,26,0.8)',
                  border:`1px solid ${password?'rgba(201,168,76,0.2)':'#1f2d3d'}`,
                  borderRadius:9,padding:'12px 14px',
                  display:'flex',alignItems:'center',gap:10,
                  transition:'border-color 0.2s',
                }}>
                  <input className="il-input" type={showPwd?'text':'password'}
                    value={password} onChange={e=>{setPassword(e.target.value);setError('')}}
                    placeholder="Enter password" autoComplete="current-password"
                    disabled={loading||fadeOut}
                    style={{letterSpacing:showPwd?'normal':'2px'}}
                  />
                  <button type="button" onClick={()=>setShowPwd(s=>!s)} disabled={loading}
                    style={{background:'none',border:'none',cursor:'pointer',color:showPwd?C.gold:C.dimmer,padding:'2px',flexShrink:0,transition:'color 0.15s'}}>
                    {showPwd
                      ? <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
                      : <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>
                    }
                  </button>
                </div>
              </div>

              {/* IBKR environment */}
              <div style={{marginBottom:24}}>
                <label style={{display:'flex',alignItems:'center',gap:5,fontSize:9,fontWeight:700,letterSpacing:'2px',color:C.dim,textTransform:'uppercase' as const,marginBottom:10}}>
                  <svg width={8} height={8} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5}><path d="M18 10h-1.26A8 8 0 1 0 9 20h9a5 5 0 0 0 0-10z"/></svg>
                  IBKR TWS Connection
                  <span style={{marginLeft:'auto',fontSize:8,color: twsStatus.paper !== null || twsStatus.live !== null ? (twsStatus.paper || twsStatus.live ? C.green : '#64748b') : C.gold,fontWeight:600,letterSpacing:'1px'}}>
                    {envTransition.active
                      ? 'SWITCHING…'
                      : twsStatus.paper === null && twsStatus.live === null ? 'DETECTING...'
                      : twsStatus.paper || twsStatus.live ? 'CONNECTED' : 'OPTIONAL'}
                  </span>
                </label>
                <div style={{display:'grid',gridTemplateColumns:'1fr 1fr',gap:10}}>
                  {(['paper','live'] as Environment[]).map(e => {
                    const ip   = e === 'paper'
                    const sel  = env === e
                    const col  = ip ? C.green : C.gold
                    const bg   = ip ? 'rgba(34,197,94,' : 'rgba(201,168,76,'
                    const twsOpen = ip ? twsStatus.paper : twsStatus.live
                    // TWS status dot: green=open, red=closed, dim=probing
                    const dotCol = twsOpen === null ? C.dimmer : twsOpen ? C.green : C.red
                    const dotLabel = twsOpen === null ? 'Detecting' : twsOpen ? 'TWS Open' : 'TWS Offline'
                    return (
                      <button key={e} type="button" className="il-env"
                        onClick={() => { setEnv(e); setUserPickedEnv(true) }}
                        disabled={loading || fadeOut}
                        style={{
                          padding:'14px 12px', borderRadius:10, cursor:'pointer',
                          fontFamily:C.font,
                          border:`1px solid ${sel ? col+'55' : '#1f2d3d'}`,
                          background: sel ? `${bg}0.09)` : 'rgba(255,255,255,0.02)',
                          color: sel ? col : C.dim, transition:'all 0.18s',
                          boxShadow: sel ? `0 0 16px ${bg}0.12)` : 'none',
                          position:'relative', overflow:'hidden',
                        }}>
                        {sel && <div style={{position:'absolute',top:0,left:0,right:0,height:2,background:`linear-gradient(90deg,transparent,${col},transparent)`}}/>}
                        {/* TWS status dot — top right */}
                        <div style={{
                          position:'absolute', top:8, right:9,
                          display:'flex', alignItems:'center', gap:3,
                          fontSize:7, color:dotCol, fontWeight:700, letterSpacing:'0.5px',
                        }}>
                          <span style={{
                            width:5, height:5, borderRadius:'50%', flexShrink:0,
                            background: dotCol,
                            boxShadow: twsOpen ? `0 0 5px ${dotCol}` : 'none',
                          }}/>
                          {dotLabel}
                        </div>
                        <div style={{fontSize:16, marginBottom:5}}>{ip ? '📋' : '⚡'}</div>
                        <div style={{fontSize:11, fontWeight:800, letterSpacing:'1.5px'}}>{ip ? 'PAPER' : 'LIVE'}</div>
                        <div style={{fontSize:9, marginTop:4, fontFamily:C.mono, opacity:0.6, letterSpacing:'0.5px'}}>
                          IBKR · Port {ip ? '7497' : '7496'} · {ip ? 'Virtual' : 'Real Money'}
                        </div>
                        {!ip && <div style={{fontSize:8,marginTop:3,color:C.red,fontWeight:700,opacity:sel?0.8:0.35,letterSpacing:'0.8px'}}>REAL CAPITAL</div>}
                      </button>
                    )
                  })}
                </div>
                <div style={{marginTop:8, fontSize:9, color:C.dimmer, letterSpacing:'0.3px'}}>
                  Optional — system works with DXFeed data when TWS is offline
                </div>
              </div>

              {/* TWS offline info — informational, does NOT block login */}
              {twsNeitherOpen && !backendOffline && !envTransition.active && (
                <div style={{
                  marginBottom:16, padding:'11px 13px', borderRadius:8,
                  background:'rgba(59,130,246,0.06)', border:'1px solid rgba(59,130,246,0.2)',
                  display:'flex', alignItems:'flex-start', gap:9,
                  animation:'err-in 0.22s ease',
                }}>
                  <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="#60a5fa" strokeWidth={2} style={{flexShrink:0,marginTop:1}}>
                    <circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/>
                  </svg>
                  <span style={{fontSize:11,color:'#93c5fd',lineHeight:1.5}}>
                    TWS is offline — you can still sign in. Market data via DXFeed. Execution available through Tastytrade/Tradier if configured. IBKR execution resumes when TWS reconnects.
                  </span>
                </div>
              )}

              {/* ── Environment Transition Banner ─────────────────────── */}
              {envTransition.active && (
                <div style={{
                  marginBottom:16, padding:'14px 15px', borderRadius:10,
                  background: envTransition.phase === 'ready'
                    ? 'rgba(34,197,94,0.08)'
                    : 'rgba(201,168,76,0.06)',
                  border: `1px solid ${envTransition.phase === 'ready' ? 'rgba(34,197,94,0.3)' : 'rgba(201,168,76,0.25)'}`,
                  animation:'err-in 0.25s ease',
                }}>
                  {/* Header */}
                  <div style={{display:'flex',alignItems:'center',gap:10,marginBottom:12}}>
                    <div style={{
                      width:28, height:28, borderRadius:7,
                      background: envTransition.phase === 'ready'
                        ? 'rgba(34,197,94,0.15)'
                        : 'rgba(201,168,76,0.12)',
                      border: `1px solid ${envTransition.phase === 'ready' ? 'rgba(34,197,94,0.3)' : 'rgba(201,168,76,0.25)'}`,
                      display:'flex', alignItems:'center', justifyContent:'center',
                    }}>
                      {envTransition.phase === 'ready'
                        ? <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="#22c55e" strokeWidth={2.5}><polyline points="20 6 9 17 4 12"/></svg>
                        : <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="#c9a84c" strokeWidth={2.5} style={{animation:'rot 1.1s linear infinite'}}><path d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>
                      }
                    </div>
                    <div>
                      <div style={{fontSize:11,fontWeight:700,color: envTransition.phase === 'ready' ? '#4ade80' : '#e2c87a',letterSpacing:'0.5px'}}>
                        {envTransition.phase === 'ready'
                          ? `${(envTransition.to || '').toUpperCase()} Environment Ready`
                          : 'Switching Environment'}
                      </div>
                      <div style={{fontSize:9,color:'#64748b',marginTop:2}}>
                        {envTransition.from?.toUpperCase()} → {envTransition.to?.toUpperCase()}
                      </div>
                    </div>
                  </div>

                  {/* Step indicators */}
                  <div style={{display:'flex',gap:6,marginBottom:10}}>
                    {(['detecting','connecting','ready'] as const).map((step, i) => {
                      const steps = ['detecting','connecting','ready']
                      const currentIdx = steps.indexOf(envTransition.phase)
                      const stepIdx = i
                      const isDone = stepIdx < currentIdx
                      const isCurrent = stepIdx === currentIdx
                      const col = isDone || (isCurrent && step === 'ready') ? '#22c55e' : isCurrent ? '#c9a84c' : '#1e293b'
                      return (
                        <div key={step} style={{flex:1,display:'flex',flexDirection:'column',alignItems:'center',gap:4}}>
                          <div style={{
                            width:'100%', height:3, borderRadius:2,
                            background: isDone ? '#22c55e' : isCurrent ? 'rgba(201,168,76,0.6)' : '#1e293b',
                            position:'relative', overflow:'hidden',
                          }}>
                            {isCurrent && step !== 'ready' && (
                              <>
                                <style>{`@keyframes env-step-pulse{0%{opacity:0.4}50%{opacity:1}100%{opacity:0.4}}`}</style>
                                <div style={{position:'absolute',inset:0,background:'#c9a84c',borderRadius:2,animation:'env-step-pulse 1.5s ease-in-out infinite'}}/>
                              </>
                            )}
                          </div>
                          <span style={{fontSize:8,color: col,fontWeight:600,letterSpacing:'0.5px',textTransform:'uppercase'}}>
                            {step === 'detecting' ? 'Detecting TWS' : step === 'connecting' ? 'Connecting' : 'Ready'}
                          </span>
                        </div>
                      )
                    })}
                  </div>

                  {/* Contextual message */}
                  <div style={{fontSize:10,color:'#94a3b8',lineHeight:1.5}}>
                    {envTransition.phase === 'detecting' && (
                      <>Waiting for {envTransition.to === 'live' ? 'Live' : 'Paper'} TWS to come online. Log into TWS and enable API connections.</>
                    )}
                    {envTransition.phase === 'connecting' && (
                      <>TWS detected — establishing connection. This takes a few seconds.</>
                    )}
                    {envTransition.phase === 'ready' && (
                      <>Connection established. Select {envTransition.to === 'live' ? 'LIVE' : 'PAPER'} and sign in.</>
                    )}
                  </div>
                </div>
              )}

              {/* Backend offline / reconnecting warning (NOT shown during env transition) */}
              {backendOffline && !envTransition.active && (
                <div style={{
                  marginBottom:16, padding:'11px 13px', borderRadius:8,
                  background: reconnecting ? 'rgba(234,179,8,0.07)' : 'rgba(239,68,68,0.08)',
                  border: `1px solid ${reconnecting ? 'rgba(234,179,8,0.28)' : 'rgba(239,68,68,0.25)'}`,
                  display:'flex', flexDirection:'column', gap:8,
                  animation:'err-in 0.22s ease',
                }}>
                  <div style={{display:'flex',alignItems:'flex-start',gap:9}}>
                    {reconnecting
                      ? <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="#fbbf24" strokeWidth={2.5} style={{flexShrink:0,marginTop:1,animation:'rot 1.1s linear infinite'}}><path d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>
                      : <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="#f87171" strokeWidth={2} style={{flexShrink:0,marginTop:1}}><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/></svg>
                    }
                    <div style={{flex:1}}>
                      <div style={{fontSize:11,color:reconnecting?'#fde68a':'#fca5a5',lineHeight:1.5,fontWeight:600}}>
                        {reconnecting
                          ? `Reconnecting to server… (attempt ${reconnectAttempt})`
                          : 'Cannot reach the server. Make sure the Intellect application is running.'}
                      </div>
                      {reconnecting && (
                        <div style={{fontSize:10,color:'#94a3b8',marginTop:4,lineHeight:1.4}}>
                          System is restarting — this page will automatically recover when the server is back online.
                        </div>
                      )}
                    </div>
                  </div>
                  {/* Animated reconnect progress bar */}
                  {reconnecting && (
                    <div style={{height:2,borderRadius:1,background:'rgba(234,179,8,0.15)',overflow:'hidden'}}>
                      <style>{`@keyframes reconn-bar{0%{transform:translateX(-100%)}100%{transform:translateX(100%)}}`}</style>
                      <div style={{height:'100%',width:'50%',background:'rgba(234,179,8,0.7)',borderRadius:1,animation:'reconn-bar 1.4s ease-in-out infinite'}}/>
                    </div>
                  )}
                </div>
              )}

              {/* Regular error */}
              {error&&(
                <div style={{
                  marginBottom:16,padding:'11px 13px',borderRadius:8,
                  background:'rgba(239,68,68,0.08)',border:'1px solid rgba(239,68,68,0.25)',
                  display:'flex',alignItems:'flex-start',gap:9,
                  animation:'err-in 0.22s ease',
                }}>
                  <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="#f87171" strokeWidth={2} style={{flexShrink:0,marginTop:1}}>
                    <path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/>
                    <line x1="12" y1="9" x2="12" y2="13"/><line x1="12" y1="17" x2="12.01" y2="17"/>
                  </svg>
                  <span style={{fontSize:11,color:'#fca5a5',lineHeight:1.5}}>{error}</span>
                </div>
              )}

              {/* Sign In */}
              <button type="submit" className="il-submit"
                disabled={!canSubmit}
                style={{
                  width:'100%',padding:'15px',borderRadius:10,border:'none',
                  background: canSubmit
                    ? `linear-gradient(135deg,${C.gold} 0%,#a8842b 100%)`
                    : 'rgba(201,168,76,0.1)',
                  color: canSubmit ? '#06090e' : C.dimmer,
                  fontFamily:C.font,fontSize:12,fontWeight:800,
                  letterSpacing:'2.5px',textTransform:'uppercase' as const,
                  cursor:'pointer',transition:'all 0.2s ease',
                  boxShadow: canSubmit ? '0 4px 18px rgba(201,168,76,0.22)' : 'none',
                  position:'relative',overflow:'hidden',
                }}>
                {loading
                  ? <span style={{display:'flex',alignItems:'center',justifyContent:'center',gap:9}}>
                      <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5} style={{animation:'rot 0.7s linear infinite'}}><path d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>
                      Authenticating...
                    </span>
                  : fadeOut
                    ? '✓  Welcome'
                    : backendOffline
                      ? <span style={{display:'flex',alignItems:'center',justifyContent:'center',gap:9}}>
                          <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5} style={{animation:'rot 0.7s linear infinite'}}><path d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>
                          Waiting for Server…
                        </span>
                      : 'Sign In'
                }
              </button>

            </form>
          </div>
        </div>

        {/* Tagline */}
        <div style={{
          marginTop:22, display:'flex', flexDirection:'column', alignItems:'center', gap:5,
          opacity:ready?1:0, transition:'opacity 0.45s ease 1.1s',
        }}>
          <div style={{ fontSize:9, color:'#334155', letterSpacing:'2.5px', textTransform:'uppercase' }}>
            Elite Algorithmic Trading
          </div>
          <div style={{
            display:'flex', alignItems:'center', gap:7,
            fontSize:10, color:'#4a6580', letterSpacing:'1.5px',
          }}>
            <span style={{color:'#1e3a52',fontSize:8}}>⬡</span>
            <span>Powered by</span>
            <span style={{
              color:C.gold, fontWeight:700, letterSpacing:'1.5px',
              fontFamily:C.mono, fontSize:10,
            }}>Interactive Brokers</span>
            <span style={{color:'#1e3a52',fontSize:8}}>⬡</span>
          </div>
        </div>

      </div>

      {/* Corners */}
      <div style={{position:'fixed',bottom:32,left:20,zIndex:6,display:'flex',alignItems:'center',gap:5,fontSize:9,color:C.dimmer,fontFamily:C.mono}}>
        <svg width={8} height={8} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>
        Encrypted · Local Only
      </div>
      {versionLabel && (
        <div style={{position:'fixed',bottom:32,right:20,zIndex:6,fontSize:9,color:C.dimmer,fontFamily:C.mono}}>
          {versionLabel}
        </div>
      )}

    </div>
  )
}
