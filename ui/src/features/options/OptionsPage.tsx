import { useState } from 'react'
import type { Intel } from '@/data/intel'
import { Chip } from '@/shared/Chip'
import { etClock } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { Segmented } from '@/shared/Segmented'
import type { Feed } from '@/shared/useFeed'
import { DataQuality } from './parts/DataQuality'
import { FlowCard } from './parts/FlowCard'
import { GammaCard } from './parts/GammaCard'
import { IvCard } from './parts/IvCard'
import { MoveCard } from './parts/MoveCard'
import { MoxyAggregate } from './parts/MoxyAggregate'
import { SignalStrip } from './parts/SignalStrip'
import { ZonesCard } from './parts/ZonesCard'
import { useIntel, useQuality } from './useIntel'
import styles from './OptionsPage.module.css'
function Cards({ intel }: { intel: Intel }) {
  return (
    <div className={styles.cards}>
      <IvCard iv={intel.iv} />
      <MoveCard move={intel.move} expiry={intel.expiry} />
      <FlowCard flow={intel.flow} />
      <GammaCard gamma={intel.gamma} />
      <ZonesCard zones={intel.zones} />
    </div>
  )
}
function Body({ feed, symbol, onSymbol }: { feed: Feed<Intel>; symbol: string | null; onSymbol: (s: string) => void }) {
  const quality = useQuality(symbol)
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.body}>
      {ready ? <Segmented label="Instrument" options={ready.value.instruments.map((s) => ({ key: s, label: s }))} value={ready.value.symbol} onChange={onSymbol} /> : null}
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The option intelligence could not be loaded for {symbol ?? 'the focused instrument'}. It may not be watched or may have no option chain. The page tries again every 5 seconds. Nothing on this page is current.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Reading the option chain…</p> : null}
      {ready ? (
        <>
          {ready.stale ? <p className={styles.stale} role="status">Showing the last figures received. The latest update failed, so they may be out of date.</p> : null}
          <SignalStrip intel={ready.value} />
          <Cards intel={ready.value} />
          {ready.value.moxy === null ? <p className={styles.loading} role="status">The Moxy aggregate is warming up: it needs more bars on at least four strikes of each side.</p> : <MoxyAggregate moxy={ready.value.moxy} />}
        </>
      ) : null}
      <DataQuality feed={quality} />
    </div>
  )
}
/** Options Intelligence: what the option chain of an instrument says right now, and whether the history behind it is enough to trade on. Context for a decision, never an order. */
export function OptionsPage() {
  const [symbol, setSymbol] = useState<string | null>(null)
  const feed = useIntel(symbol)
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.page}>
      <PageHeader title="Options Intelligence" subtitle={ready ? `${ready.value.symbol} · expiry ${ready.value.expiry} · updated ${etClock(ready.value.generated_at)}` : 'Connecting…'}>
        {ready ? <Chip tone={ready.stale ? 'warn' : 'live'}>{ready.stale ? 'Option feed STALE' : 'Option feed LIVE'}</Chip> : null}
      </PageHeader>
      <Body feed={feed} symbol={symbol} onSymbol={setSymbol} />
    </div>
  )
}
