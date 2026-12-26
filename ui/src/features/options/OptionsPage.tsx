import { useState, type ReactNode } from 'react'
import type { HistoryReadiness, Intelligence } from '@/contract/types'
import { marketEngine, type MarketEngine } from '@/data/market'
import { Chip } from '@/shared/Chip'
import { dateWritten } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'
import { NeedsApp } from '@/shared/NeedsApp'
import { PageHeader } from '@/shared/PageHeader'
import { Segmented } from '@/shared/Segmented'
import { Stale } from '@/shared/Stale'
import { SyntheticMark } from '@/shared/SyntheticMark'
import { isOld, type Asked } from '@/shared/useAsked'
import { WAITING } from '@/shared/useFollowed'
import { useNow } from '@/shared/useNow'
import { DataQuality } from './parts/DataQuality'
import { FlowCard } from './parts/FlowCard'
import { GammaCard } from './parts/GammaCard'
import { IvCard } from './parts/IvCard'
import { MoveCard } from './parts/MoveCard'
import { MoxyAggregate } from './parts/MoxyAggregate'
import { SignalStrip } from './parts/SignalStrip'
import { ZonesCard } from './parts/ZonesCard'
import { FIGURES_MS, useOptions } from './useOptions'
import styles from './OptionsPage.module.css'

type Figures = ReturnType<typeof useOptions>

/** Some answer is an invented one: the mark stands before any figure is read. */
const synthetic = (readiness: HistoryReadiness | null): boolean => readiness?.instruments.some((i) => i.source === 'synthetic') === true

/** The word of the price feed as the engine sent it last, or that it was not answered. */
function PriceChip({ quote }: { readonly quote: Figures['quote'] }) {
  if (quote.problem !== null) return <Chip tone="warn">{quote.problem === WAITING ? 'Price feed: waiting' : 'Price feed: not answered'}</Chip>
  if (quote.data === null) return <Chip tone="warn">Price feed: …</Chip>
  return <Chip tone={quote.data.quality === 'LIVE' ? 'live' : 'warn'}>{`Price feed: ${quote.data.quality}`}</Chip>
}

/** STALE while the figures of the cards are old. */
function FiguresChip({ intelligence }: { readonly intelligence: Figures['intelligence'] }) {
  const now = useNow().getTime()
  return isOld(intelligence, FIGURES_MS, now) ? <Chip tone="warn">Figures STALE</Chip> : null
}

function Cards({ intel, mark }: { readonly intel: Intelligence; readonly mark: ReactNode }) {
  return (
    <>
      <SignalStrip intel={intel} />
      <div className={styles.cards}>
        <IvCard iv={intel.iv} currency={intel.currency} />
        <MoveCard intel={intel} />
        <FlowCard intel={intel} />
        <GammaCard intel={intel} />
        <ZonesCard intel={intel} />
      </div>
      <MoxyAggregate moxy={intel.moxy} mark={mark} />
    </>
  )
}

function Missing({ problem, what }: { readonly problem: string | null; readonly what: string }) {
  if (problem === null) return <p className={styles.loading} role="status">{what}</p>
  return <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>{problem} The page tries again every few seconds. Nothing on this page is current.</div>
}

function Body({ figures, symbol, onSymbol }: { readonly figures: Figures; readonly symbol: string; readonly onSymbol: (s: string) => void }) {
  const { intelligence, readiness } = figures
  const intel = intelligence.data
  if (intel === null) return <Missing problem={intelligence.problem} what="Reading the option chain…" />
  // Without the source of the figures nobody knows whether they are invented, so none is shown.
  if (readiness.data === null) return <Missing problem={readiness.problem} what="Reading where these figures come from…" />
  const instruments = intel.instruments.map((s) => ({ key: s, label: s }))
  // The wide panels scroll out of sight of the head, so each says it for itself (33 §5).
  const mark = synthetic(readiness.data) ? <SyntheticMark /> : null
  return (
    <>
      {instruments.length > 0 ? <Segmented label="Instrument" options={instruments} value={symbol} onChange={onSymbol} /> : null}
      <Stale asked={intelligence} everyMs={FIGURES_MS} className={styles.stale} />
      {intel.expiry === null ? <p className={styles.empty} role="status">No {intel.symbol} options that expire today are loaded, so most cards are empty.</p> : null}
      {intel.spot === null ? <p className={styles.empty} role="status">No prices of {intel.symbol} have arrived yet, so there is nothing to work out. Wait a moment. If nothing comes, close Intellect and open it again.</p> : null}
      <Cards intel={intel} mark={mark} />
      <DataQuality readiness={readiness} symbol={intel.symbol} mark={mark} />
    </>
  )
}

/** The instrument, the expiry and the time of the figures, or that there are none. */
function subtitleOf({ data, problem }: Asked<Intelligence>): string {
  if (data === null) return problem === null ? 'Connecting…' : 'No figures'
  const expiry = data.expiry === null ? 'no expiry today' : `expiry ${dateWritten(data.expiry)}`
  return `${data.symbol} · ${expiry} · updated ${etClock(data.now)}`
}

function Live({ engine }: { readonly engine: MarketEngine }) {
  const [symbol, setSymbol] = useState('SPX')
  const figures = useOptions(engine, symbol)
  return (
    <div className={styles.page}>
      <PageHeader title="Options Intelligence" subtitle={subtitleOf(figures.intelligence)}>
        {synthetic(figures.readiness.data) ? <SyntheticMark /> : null}
        <FiguresChip intelligence={figures.intelligence} />
        <PriceChip quote={figures.quote} />
      </PageHeader>
      <div className={styles.body}><Body figures={figures} symbol={symbol} onSymbol={setSymbol} /></div>
    </div>
  )
}

/** Options Intelligence: what the option chain of an instrument says right now, and whether the history behind it is enough to trade on. Context for a decision, never an order. */
export function OptionsPage() {
  const [engine] = useState(() => marketEngine())
  if (engine !== null) return <Live engine={engine} />
  return (
    <div className={styles.page}>
      <PageHeader title="Options Intelligence" subtitle="Open in the app" />
      <div className={styles.body}><NeedsApp title="Options Intelligence" /></div>
    </div>
  )
}
