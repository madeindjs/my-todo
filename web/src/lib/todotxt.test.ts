import { describe, expect, it } from 'vitest'
import cases from '../../../tests/fixtures/todotxt_cases.json'
import { format, isDate, isPrivate, parse, type ParsedTask } from './todotxt'

type Case = { name: string; input: string; parsed: ParsedTask; canonical: string }

describe('todo.txt parser (shared fixtures with the Rust parser)', () => {
  for (const c of cases as Case[]) {
    it(`parses: ${c.name}`, () => {
      expect(parse(c.input)).toEqual(c.parsed)
    })
    it(`formats: ${c.name}`, () => {
      expect(format(c.parsed)).toBe(c.canonical)
    })
    it(`round-trips: ${c.name}`, () => {
      expect(parse(c.canonical)).toEqual(c.parsed)
    })
  }
})

describe('helpers', () => {
  it('detects @private case-insensitively', () => {
    expect(isPrivate(['shop', 'Private'])).toBe(true)
    expect(isPrivate(['privately'])).toBe(false)
  })
  it('validates calendar dates', () => {
    expect(isDate('2028-02-29')).toBe(true)
    expect(isDate('2026-02-29')).toBe(false)
    expect(isDate('2026-1-01')).toBe(false)
  })
})
