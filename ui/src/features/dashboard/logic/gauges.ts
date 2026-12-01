// Colour thresholds for the System and Market Data panels, as named tones (CSS maps tone → colour).
import type { Tone } from '@/shared/KeyValueRow'

export const cpuTone = (percent: number): Tone => (percent > 80 ? 'bad' : percent > 50 ? 'warn' : 'good')

export const latencyTone = (ms: number): Tone => (ms > 2000 ? 'bad' : ms > 500 ? 'warn' : 'muted')

export const memoryTone = (status: 'healthy' | 'warning' | 'critical'): Tone =>
  status === 'critical' ? 'bad' : status === 'warning' ? 'warn' : 'good'

/** Memory in use as a share of the watchdog's restart threshold, 0–100. */
export function memoryPercent(memoryMb: number, restartMb: number): number {
  return Math.min(100, Math.round((memoryMb / restartMb) * 100))
}

/** Slot usage. 94+ of the limit is critical, 91+ is a warning. Unlimited plans are always healthy. */
export function slotTone(slots: number, limit: number): Tone {
  if (limit >= 999 || limit === 0) return 'good'
  return slots >= 94 ? 'bad' : slots >= 91 ? 'warn' : 'good'
}

export function slotPercent(slots: number, limit: number): number {
  if (limit >= 999) return Math.min(30, Math.round((slots / 200) * 100))
  return limit > 0 ? Math.round((slots / limit) * 100) : 0
}
