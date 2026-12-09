import { describe, expect, it } from 'vitest'
import { relativeTime } from './utils'

describe('relativeTime', () => {
  const now = Date.parse('2026-12-08T12:00:00Z')
  it('handles missing values', () => expect(relativeTime(null, now)).toBe('—'))
  it('formats recent times', () => expect(relativeTime('2026-12-08T11:59:30Z', now)).toBe('just now'))
  it('formats hours and days', () => {
    expect(relativeTime('2026-12-08T09:00:00Z', now)).toBe('3 hours ago')
    expect(relativeTime('2026-12-07T12:00:00Z', now)).toBe('yesterday')
  })
})
