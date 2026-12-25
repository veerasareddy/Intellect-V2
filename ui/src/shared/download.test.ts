import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { downloadText, KEEP_ADDRESS_MS } from './download'

const link = { href: '', download: '', click: vi.fn() }
const create = vi.fn<(blob: Blob) => string>(() => 'blob:tauri://localhost/1')
const revoke = vi.fn()

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('document', { createElement: () => link })
  vi.stubGlobal('URL', { createObjectURL: create, revokeObjectURL: revoke })
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

describe('downloadText', () => {
  it('clicks a link with the name and the text behind its address', async () => {
    downloadText('a.json', 'é', 'application/json')
    expect(link).toMatchObject({ href: 'blob:tauri://localhost/1', download: 'a.json' })
    expect(link.click).toHaveBeenCalledOnce()
    const blob = create.mock.calls[0]?.[0]
    expect(blob?.type).toBe('application/json')
    await expect(blob?.text()).resolves.toBe('é')
  })

  it('keeps the address until the file has surely been read, and then gives it back', () => {
    downloadText('a.csv', 'x')
    vi.advanceTimersByTime(KEEP_ADDRESS_MS - 1)
    expect(revoke).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(revoke).toHaveBeenCalledExactlyOnceWith('blob:tauri://localhost/1')
    expect(KEEP_ADDRESS_MS).toBe(60_000)
  })
})
