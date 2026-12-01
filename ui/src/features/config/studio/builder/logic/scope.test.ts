import { describe, expect, it } from 'vitest'
import type { Catalogue } from '@/data/studio'
import { scoped } from './scope'
const rule = (type: string, sources: Catalogue['rules'][number]['sources']): Catalogue['rules'][number] => ({ type, label: type, category: 'x', sentence: type, semantics: '', params: [], sources, warmup_base: 1, warmup_add: [] })
const catalogue = { rules: [rule('all', ['instrument', 'vix', 'strike']), rule('priced', ['instrument', 'strike']), rule('trend', ['instrument'])] } as unknown as Catalogue
describe('the catalogue as one place may use it', () => {
  it('drops the conditions that cannot look at an allowed source, and the sources that are not allowed', () => {
    expect(scoped(catalogue, ['strike']).rules.map((r) => [r.type, r.sources])).toEqual([['all', ['strike']], ['priced', ['strike']]])
    expect(scoped(catalogue, ['instrument', 'vix']).rules.map((r) => [r.type, r.sources])).toEqual([['all', ['instrument', 'vix']], ['priced', ['instrument']], ['trend', ['instrument']]])
  })
})
