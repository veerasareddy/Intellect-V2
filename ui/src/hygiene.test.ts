import { readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

const STRAY = /(\.(bak|orig|rej|tmp|swp)|~)$/

function walk(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    return statSync(path).isDirectory() ? walk(path) : [path]
  })
}

describe('repository hygiene', () => {
  it('has no stray backup or temporary files in the UI source or tests', () => {
    const roots = ['src', 'tests'].map((r) => join(process.cwd(), r))
    const stray = roots.flatMap(walk).filter((file) => STRAY.test(file))
    expect(stray).toEqual([])
  })
})
