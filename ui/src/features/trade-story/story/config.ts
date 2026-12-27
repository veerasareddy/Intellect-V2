// What was configured, as words. The page compares nothing: an adjustment is the engine's own record
// of a value it changed.
import type { DecisionDetail, ResolvedSetting, SettingValue } from '@/contract/types'
import { label } from '../logic/names'
import { currencyIn, namedValue } from '../logic/values'
import { gateLabel, valueRows, conditionRows } from '../logic/words'

/** The strategy's id is no part of the name: "lane.spx_oss_2m.vog.min_bars" is "vog min_bars". */
const short = (key: string): string => key.replace(/^lane\.[^.]+\./, '').replaceAll('.', ' ')

export const settingName = (key: string): string => label(short(key))

export const settingText = (key: string, value: SettingValue, currency: string | null): string =>
  (value === '' || (Array.isArray(value) && value.length === 0) ? '—' : namedValue(short(key).replace('vog ', ''), value, currency))

export const settingRows = (resolved: Readonly<Record<string, ResolvedSetting>>, currency: string | null): readonly (readonly [string, string])[] =>
  Object.entries(resolved).map(([key, setting]) => [settingName(key), settingText(key, setting.value, currency)] as const)

const RESULT = { PASS: 'passed', FAIL: 'failed', SKIP: 'not used' } as const

/** What the engine observed at each gate of the decision. */
export const observedRows = (decision: DecisionDetail, currency: string | null): readonly { readonly gate: string; readonly result: string; readonly seen: string }[] =>
  decision.gates.map((g) => {
    const money = currencyIn(Object.values(g.values)) ?? currency
    return {
      gate: gateLabel(g.gate), result: RESULT[g.verdict],
      seen: [...valueRows(g.values, money), ...conditionRows(g.conditions, money)].map(([name, value]) => `${name} ${value}`).join(' · ') || '—',
    }
  })
