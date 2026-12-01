import { useQuery } from '@tanstack/react-query'
import { z } from 'zod'
import { getJson } from './http'

const instrument = z.object({
  symbol: z.string(),
  name: z.string(),
  exchange: z.string(),
  color: z.string(),
  scannable: z.boolean(),
  currency: z.string().length(3),
})

const reply = z.object({ data: z.object({ instruments: z.array(instrument) }) })

type Instrument = z.infer<typeof instrument>

const EMPTY: readonly Instrument[] = []

/** The instrument registry. Cached for a minute and shared by every component that asks. */
export function useInstruments(): { readonly instruments: readonly Instrument[] } {
  const query = useQuery({
    queryKey: ['instruments'],
    staleTime: 60_000,
    queryFn: async () => {
      const result = await getJson('/api/config/instruments', reply)
      if (!result.ok) throw new Error('instruments unavailable')
      return result.data.data.instruments
    },
  })
  return { instruments: query.data ?? EMPTY }
}

/** The ISO currency an instrument is quoted in, from the registry. Null until the registry has loaded. */
export function currencyOf(instruments: readonly Instrument[], symbol: string): string | null {
  return instruments.find((i) => i.symbol === symbol)?.currency ?? null
}
