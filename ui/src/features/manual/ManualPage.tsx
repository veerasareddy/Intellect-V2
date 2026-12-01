import { useState } from 'react'
import { Chip } from '@/shared/Chip'
import { etClock } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { RouteChips } from './parts/RouteChips'
import { useManual } from './useManual'
import { useStrip } from './useStrip'
import { Workstation } from './Workstation'
import styles from './ManualPage.module.css'
/** Place a trade as fast and safely as possible: instrument, chart, option chain, ticket, and the working orders and positions of the instrument on screen. */
export function ManualPage() {
  const [broker, setBroker] = useState<string | null>(null)
  const { feed, reload } = useManual(broker)
  const strip = useStrip()
  const [legend, setLegend] = useState(false)
  const ready = feed.state === 'ready' ? feed : null
  const stripReady = strip.feed.state === 'ready' ? strip.feed.value : null
  return (
    <div className={styles.page}>
      <PageHeader title="Manual Orders" environment={ready?.value.environment} subtitle={ready ? `Updated ${etClock(ready.value.generated_at)} · ${ready.value.symbol}` : 'Connecting…'}>
        {ready ? <><Chip tone={ready.stale ? 'warn' : 'live'}>{ready.stale ? 'Manual feed STALE' : 'Manual feed LIVE'}</Chip><RouteChips data={ready.value} onBroker={setBroker} onLegend={() => { setLegend(true) }} /></> : null}
      </PageHeader>
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The order screen could not be loaded. Orders cannot be sent from it. The page tries again every second.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading the instruments and the option chain…</p> : null}
      {ready ? <Workstation key={ready.value.symbol} data={ready.value} stale={ready.stale} strip={stripReady} reload={reload} reloadStrip={strip.reload} legend={legend} onLegend={setLegend} /> : null}
    </div>
  )
}
