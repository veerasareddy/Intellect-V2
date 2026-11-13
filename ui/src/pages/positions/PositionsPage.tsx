// Positions (docs/ui/wireframes/positions.md, REQ-UI-026). Single-leg exposure only.
import { useState } from 'react'
import { parseContractId } from '../../contract/contractId'
import { ConfirmBox, PageHeader, run, useSystem } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Btn, Chip, hms, HeroCard, money, SectionCard, signColor } from '../../dna/components'
import { instrument } from '../../mock/fixtures/instruments'
import { OrdersTable, PositionsTable, useOrders, usePositions, useSpreads } from '../shared'

const CLOSE = Date.UTC(2026, 10, 12, 21, 0)
const multOf = (contract: string) => instrument(parseContractId(contract).symbol).multiplier

export default function PositionsPage() {
  const sys = useSystem()
  const orders = useOrders() ?? []
  const positions = usePositions() ?? []
  const spreads = useSpreads() ?? []
  const go = useUi((s) => s.setPage)
  const [confirm, setConfirm] = useState<null | 'cancel' | 'flatten'>(null)

  const open = positions.reduce((s, p) => s + Number(p.pnl), 0)
  const ifTargets = positions.reduce((s, p) => s + (p.protection.targetPx ? (Number(p.protection.targetPx) - Number(p.avgCost)) * p.qty * multOf(p.contract) : 0), 0)
  const left = sys ? Math.max(0, (CLOSE - sys.now) / 1000) : null
  const withPos = new Set(positions.map((p) => p.tradeId))
  const entries = orders.filter((o) => !withPos.has(o.tradeId)) // working entries that have no fill yet
  const unprotected = positions.filter((p) => p.protection.working === 0 && p.policy !== 'USER_MANAGED').length

  return (
    <div className="page" data-testid="positions-page">
      <PageHeader title="Positions">
        {unprotected > 0 && <Chip tone="offline">⚠ {unprotected} without a protective sell</Chip>}
        {spreads.length > 0 && <button type="button" className="chip" style={{ cursor: 'pointer' }} onClick={() => go('spreads')}>{spreads.length} spread(s) → Spread Manager</button>}
        <span className="grow" />
        <Btn tone="red" disabled={!orders.length} onClick={() => setConfirm('cancel')} testId="pos-cancel-all">✕ Cancel All</Btn>
        <Btn tone="red" disabled={!positions.length} onClick={() => setConfirm('flatten')} testId="pos-flatten-all">⚡ Flatten All</Btn>
      </PageHeader>

      <div className="grid" style={{ gridTemplateColumns: 'repeat(5, minmax(0,1fr))', marginBottom: 8 }} data-testid="positions-hero">
        <HeroCard accent label="Open P/L" value={money(open.toFixed(2), { sign: true })} color={signColor(open)} testId="hero-net" />
        <HeroCard label="Positions" value={positions.length} testId="hero-positions" />
        <HeroCard label="Working orders" value={orders.length} testId="hero-working" />
        <HeroCard label="If targets fill" value={money(ifTargets.toFixed(2), { sign: true })} color={signColor(ifTargets)} />
        <HeroCard label="Time to close" value={hms(left)} sub="16:00 ET" />
      </div>

      <SectionCard title="Open positions" testId="pos-positions" right={<span className="dim">working orders sit under their position</span>}>
        <PositionsTable positions={positions} orders={orders} />
      </SectionCard>
      {entries.length > 0 && (
        <SectionCard title="Entries still working" style={{ marginTop: 8 }} testId="pos-entries"><OrdersTable orders={entries} /></SectionCard>
      )}

      {confirm === 'cancel' && <ConfirmBox title={`Cancel all ${orders.length} working orders?`} okText="Cancel all" onCancel={() => setConfirm(null)} onOk={async () => { await run('cancel_all', {}, 'Cancel all sent'); setConfirm(null) }} text="Cancelling a protective sell on a system-managed position makes that position user managed, so the engine does not re-place it. Spread combos are not touched." />}
      {confirm === 'flatten' && <ConfirmBox title={`Flatten ${positions.length} positions?`} okText="Flatten all" onCancel={() => setConfirm(null)} onOk={async () => { await run('flatten_all', {}, 'Flatten all: exit ladders started'); setConfirm(null) }} text="Exits every single-leg position through the exit ladder. Spreads are closed from the Spread Manager." />}
    </div>
  )
}
