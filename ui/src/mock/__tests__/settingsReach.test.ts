import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { FIELDS } from '@engine/config'
import { isIncluded } from '../settingsFields'
import { NOT_READ_YET } from '../settingsReach'
// Config must be the dictator: a setting the page offers is read by the engine at the moment of use. This keeps the list of the ones that
// are not read yet true, so the page never says "in force" about a setting nothing reads.
const walk = (d: string): string[] => readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? (['__tests__', 'fixtures'].includes(e.name) ? [] : walk(join(d, e.name))) : e.name.endsWith('.ts') ? [join(d, e.name)] : []))
const SOURCE = [...walk('src/engine'), ...walk('src/mock')].filter((f) => !/configRules|engine[/\\]config\.ts|mock[/\\]settings/.test(f)).map((f) => readFileSync(f, 'utf8')).join('\n')
const escape = (text: string): string => text.replace(/\./g, '\\.')
function isRead(template: string): boolean {
  if (!template.includes('{')) return SOURCE.includes(`'${template}'`) || SOURCE.includes(`"${template}"`) || SOURCE.includes(`\`${template}\``)
  const pre = template.slice(0, template.indexOf('{')), post = template.slice(template.lastIndexOf('}') + 1)
  return new RegExp(`${escape(pre)}\\$\\{[^}]*\\}${escape(post)}`).test(SOURCE) || (post !== '' && SOURCE.includes(`'${post.replace(/^\./, '')}'`))
}
describe('every setting the Config page offers (REQ-CFG-011)', () => {
  const offered = [...new Set(FIELDS.filter(isIncluded).map((f) => f.template))]
  it('is read by the engine, unless it is on the list of settings not read yet', () => {
    expect(offered.filter((t) => !isRead(t) && !NOT_READ_YET.has(t))).toEqual([])
  })
  it('is not on the not-read list once something reads it, so the list never claims more than it should', () => {
    expect(offered.filter((t) => isRead(t) && NOT_READ_YET.has(t))).toEqual([])
  })
  it('keeps the not-read list to settings that exist', () => {
    expect([...NOT_READ_YET].filter((t) => !offered.includes(t))).toEqual([])
  })
})
