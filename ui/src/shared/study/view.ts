// What the study of one trade draws, whoever answered it. Its caller fills this in; nothing here or in
// the dialog works out a figure.
import type { ChartBars } from '@/shared/chart/chartBars'

/** One moment of the trade. */
export interface StudyMoment { readonly t: string; readonly price: number | null }
export interface StudyFill { readonly t: string; readonly side: 'BUY' | 'SELL'; readonly qty: number; readonly price: number; readonly instrumentPrice: number | null }
export interface StudyChart { readonly frame: string; readonly covered: boolean; readonly bars: ChartBars; readonly volumeNote: string | undefined }

export interface StudyView {
  readonly symbol: string
  readonly contractLabel: string
  readonly direction: string
  readonly qty: number
  readonly currency: string
  readonly zone: string
  readonly by: { readonly kind: 'HAND' | 'OUTSIDE' | 'SCANNER'; readonly scanner: string | null; readonly trigger: string | null }
  /** The result of the strike's own check; null when there was none. */
  readonly vog: string | null
  readonly shield: string | null
  /** The target as words, "+25%". */
  readonly target: string | null
  readonly entry: StudyMoment | null
  readonly exit: StudyMoment | null
  readonly exitReason: string | null
  /** The result as words, with its sign for the colour; null while there is none. */
  readonly result: { readonly sign: number; readonly text: string } | null
  readonly fills: readonly StudyFill[]
  /** Null when the bars are no longer kept. */
  readonly charts: { readonly instrument: StudyChart; readonly option: StudyChart } | null
}
