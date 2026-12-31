// A condition as the sentence of its catalogue row, with a gap for each value (12 §9.2), and the
// bounds that a typed value must keep. Numbers stay the engine's decimal texts: nothing is rounded.
import type { CatalogueParam, CatalogueRule, ConditionGroup } from '@/contract/types'
import { isGroup, type Value } from './tree'
type Piece = { readonly kind: 'text'; readonly text: string } | { readonly kind: 'param'; readonly param: CatalogueParam }
/** The sentence cut at its gaps. A gap that names no value of the rule stays as it is written. */
export function pieces(rule: CatalogueRule): readonly Piece[] {
  return rule.sentence.split(/(\{\w+\})/).filter((part) => part !== '').map((part): Piece => {
    const param = rule.params.find((one) => `{${one.name}}` === part)
    return param === undefined ? { kind: 'text', text: part } : { kind: 'param', param }
  })
}
const DECIMAL = /^-?\d+(\.\d+)?$/
/** A decimal text as a whole number of units of `places` decimal places. */
function scaled(text: string, places: number): bigint {
  const negative = text.startsWith('-')
  const [whole = '0', fraction = ''] = text.replace('-', '').split('.')
  const units = BigInt(`${whole}${fraction.padEnd(places, '0')}`)
  return negative ? -units : units
}
const placesOf = (text: string): number => text.split('.')[1]?.length ?? 0
/** Whether the decimal text lies between the two ends, compared exactly. */
function decimalInside(text: string, min: string, max: string): boolean {
  const places = Math.max(placesOf(text), placesOf(min), placesOf(max))
  const value = scaled(text, places)
  return value >= scaled(min, places) && value <= scaled(max, places)
}
/** The value that the typed text stands for, or null where it is not one the catalogue allows. */
export function typedValue(param: CatalogueParam, typed: string): Value | null {
  const type = param.value_type
  const text = typed.trim()
  if ('choice' in type) return type.choice.options.some((option) => option.key === text) ? text : null
  if ('int' in type) {
    if (!/^-?\d+$/.test(text)) return null
    const value = Number(text)
    return value >= type.int.min && value <= type.int.max ? value : null
  }
  return DECIMAL.test(text) && decimalInside(text, type.decimal.min, type.decimal.max) ? text : null
}
/**
 * How many values of the tree the catalogue does not allow: typed outside their bounds, or of a
 * condition the catalogue does not know. A draft with one is not sent.
 */
export function unfit(tree: ConditionGroup, rules: readonly CatalogueRule[]): number {
  return tree.members.reduce((sum, member) => {
    if (isGroup(member)) return sum + unfit(member, rules)
    const rule = rules.find((one) => one.type === member.type)
    if (rule === undefined) return sum + 1
    return sum + rule.params.filter((param) => typedValue(param, String(member[param.name] ?? '')) === null).length
  }, 0)
}
/** The ends of a number, as the field says them. */
export function boundsText(param: CatalogueParam): string {
  const type = param.value_type
  if ('int' in type) return `A whole number from ${String(type.int.min)} to ${String(type.int.max)}.`
  if ('decimal' in type) return `A number from ${type.decimal.min} to ${type.decimal.max}.`
  return 'One of the choices.'
}
