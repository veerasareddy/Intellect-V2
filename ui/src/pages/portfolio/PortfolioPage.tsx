// Portfolio (docs/ui/wireframes/portfolio.md, REQ-UI-032, REQ-UI-033).
// Where the money is and whether the plan is on track. DRY-book trades never count here.
import { useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { VenueView, WealthPlanView } from '../../contract/live'
import { PageHeader } from '../../app/Shell'
import { useUi } from '../../app/store'
import { money, SectionCard, signColor, StatusBadge } from '../../dna/components'

export default function PortfolioPage() {
  const venues = useTopic<VenueView[]>('venues')
  const plans = useTopic<WealthPlanView[]>('wealth')
  const go = useUi((s) => s.setPage), set = useUi((s) => s.set)
  const active = plans?.find((p) => p.active)
  const w = plans?.find((p) => p.plan === active?.plan) ?? active
  const row = w ? w.ladder[w.week - 1] : undefined
  const pnlRows = w ? w.journal.filter((j) => j.kind === 'TRADE_PNL') : []
  const week = pnlRows.reduce((s, j) => s + Number(j.amount), 0)
  const fromSpreads = pnlRows.filter((j) => j.structure === 'SPREAD').reduce((s, j) => s + Number(j.amount), 0)
  return (
    <div className="page" data-testid="portfolio-page">
      <PageHeader title="Portfolio" />
      <div className="grid" style={{ gridTemplateColumns: 'repeat(4, minmax(0,1fr))', marginBottom: 8 }} data-testid="broker-cards">
        {(venues ?? []).map((v) => {
          const a = v.accounts[0]
          return (
            <SectionCard key={v.venue} title={`${VENUE_LABEL[v.venue]}${a ? ` ····${a.account.slice(-4)}` : ''}`} right={<StatusBadge tone={v.state === 'READY' ? 'green' : v.state === 'NOT_LINKED' ? 'dim' : 'red'}>{v.state.replace('_', ' ')}</StatusBadge>} testId={`broker-card-${v.venue}`} style={{ opacity: a ? 1 : 0.6 }}>
              {a ? (
                <div className="kv">
                  <span>Net liq</span><span style={{ fontWeight: 800 }}>{money(a.netLiq)}</span><span>Cash</span><span>{money(a.cash)}</span>
                  <span>Buying power</span><span>{money(a.buyingPower)}</span><span>Today</span><span style={{ color: signColor(a.todayPnl) }}>{money(a.todayPnl, { sign: true })}</span>
                  <span>Positions</span><span>{a.positions}</span><span>Day trades left</span><span>{a.dayTrades}</span>
                </div>
              ) : <div className="dim">Not linked. <button type="button" className="btn sm" onClick={() => { set({ configSection: 'brokers_and_routing' }); go('config') }}>Link in Config →</button></div>}
            </SectionCard>
          )
        })}
      </div>

      {w && row && (
        <button type="button" className="hero tone-gold" style={{ width: '100%', textAlign: 'left', cursor: 'pointer', color: 'inherit', font: 'inherit' }} onClick={() => go('wealth')} data-testid="wealth-summary">
          <div className="row wrap" style={{ gap: 28 }}>
            <div><div className="hero-label">Wealth plan</div><div className="hero-value" style={{ color: 'var(--gold)' }}>{w.plan}</div><div className="hero-sub">week {w.week} of {w.ladder.length} · grade {w.grade}</div></div>
            <div><div className="hero-label">This week</div><div className="hero-value" style={{ color: signColor(week) }}>{money(week.toFixed(2), { sign: true })}</div><div className="hero-sub">of {money(String(row.profit))} target · spreads {money(fromSpreads.toFixed(2), { sign: true })}</div></div>
            <div><div className="hero-label">Book capital</div><div className="hero-value">{money(w.book)}</div><div className="hero-sub">sizing {money(w.sizing)}</div></div>
            <span className="grow" />
            <span className="btn gold">Open Wealth tracker →</span>
          </div>
        </button>
      )}
    </div>
  )
}
