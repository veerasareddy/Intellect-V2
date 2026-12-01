// The age shown beside each price: where the number came from and how old it is. A value derived
// from the option chain or a cached bar is labelled as such and never shown as a live print.
interface PriceAge {
  readonly text: string
  readonly tone: 'good' | 'ok' | 'warn' | 'none'
  readonly title: string
}

const SOURCE_LABEL: Readonly<Record<string, string>> = { chain_atm: 'chain', bar_close: 'bar close' }

export function priceAge(meta: { source?: string | null | undefined; age_sec?: number | null | undefined } | undefined): PriceAge {
  const source = meta?.source
  if (!meta || source == null || source === 'none') {
    return { text: 'no feed', tone: 'none', title: 'No market-data source for this symbol' }
  }
  if (source !== 'tick') {
    const label = SOURCE_LABEL[source] ?? source
    return { text: label, tone: 'warn', title: `Derived from ${label}, not a live quote — the feed has not printed for this symbol` }
  }
  const age = meta.age_sec
  if (age == null) return { text: '—', tone: 'none', title: '' }
  // Sub-2s is what the order path needs; under 30s is a live feed; beyond that the symbol has gone quiet.
  const tone = age <= 2 ? 'good' : age <= 30 ? 'ok' : 'warn'
  const text = age < 1 ? '<1s' : age < 60 ? `${String(Math.round(age))}s` : `${String(Math.round(age / 60))}m`
  return { text, tone, title: `Last tick ${age.toFixed(1)}s ago (from the feed, not the page refresh)` }
}
