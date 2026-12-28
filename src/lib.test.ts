import { describe, expect, it } from 'vitest'
import { bytes, date, parent } from './lib'
describe('display helpers', () => {
  it('formats sizes without invalid values', () => {
    expect(bytes(0)).toBe('0 B')
    expect(bytes(1024)).toBe('1 KB')
    expect(bytes(1073741824)).toBe('1 GB')
    expect(bytes(Number.NaN)).toBe('0 B')
  })
  it('preserves Windows drive roots when navigating up', () => {
    expect(parent('C:\\Users\\Chandan')).toBe('C:\\Users')
    expect(parent('C:\\Users')).toBe('C:\\')
  })
  it('handles missing timestamps', () => expect(date(0)).toBe('Unknown'))
})

