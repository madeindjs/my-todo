import { describe, expect, it } from 'vitest'
import { ulid } from './ulid'

describe('ulid', () => {
  it('is 26 Crockford base32 characters', () => {
    expect(ulid()).toMatch(/^[0-9A-HJKMNP-TV-Z]{26}$/)
  })
  it('encodes the timestamp first so ids sort by creation time', () => {
    expect(ulid(1_700_000_000_000).slice(0, 10)).toBe('01HF7YAT00')
    expect(ulid(1_700_000_000_000) < ulid(1_800_000_000_000)).toBe(true)
  })
  it('is unique', () => {
    const ids = new Set(Array.from({ length: 1000 }, () => ulid()))
    expect(ids.size).toBe(1000)
  })
})
