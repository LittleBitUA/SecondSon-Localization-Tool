import { describe, expect, it } from 'vitest'
import { fromDisplay, newlineCount, overflowSpans, pieces, preview, tagSpans, tagsOf, toDisplay, visibleLength } from './text'

describe('game text helpers', () => {
  it('shows private-use codes and restores them exactly', () => {
    const s = 'MISSION FAILED\nYou fled'
    const d = toDisplay(s)
    expect(d).toContain('⟦F003⟧')
    expect(d).not.toMatch(/[-]/)
    expect(fromDisplay(d)).toBe(s)
  })
  it('round-trips every private-use code point', () => {
    for (const c of [0xe000, 0xf08c, 0xf0f0, 0xf116, 0xf8ff]) {
      const s = `a${String.fromCharCode(c)}b`
      expect(fromDisplay(toDisplay(s))).toBe(s)
    }
  })
  it('does not turn a literal backslash-n into a newline or vice versa', () => {
    expect(newlineCount('a\nb')).toBe(1)
    expect(newlineCount('a\\nb')).toBe(0)
    expect(fromDisplay(toDisplay('a\\nb'))).toBe('a\\nb')
    expect(toDisplay('a\nb')).toBe('a\nb')
  })
  it('lists protected tags in order (same rule as the Rust QA)', () => {
    expect(tagsOf('X %s {player_name}')).toEqual(['⟦F003⟧', '%s', '{player_name}', '⟦F005⟧'])
    expect(tagsOf('plain text')).toEqual([])
  })
  it('counts visible length without icon codes', () => {
    expect(visibleLength(' Продовжити')).toBe(11)
  })
  it('previews multi-part segments on one line', () => {
    expect(preview(['a\nb', 'c'])).toBe('a ⏎ b ¶ c')
  })
  it('splits text into pieces for highlighting', () => {
    const p = pieces('xy\nz', true)
    expect(p.map((q) => q.kind)).toEqual(['text', 'tag', 'text', 'nl', 'text'])
    expect(p[3].text).toContain('↵')
  })
})

describe('editor highlighting spans', () => {
  it('finds tokens and placeholders by character range', () => {
    const t = 'Hi ⟦F003⟧ %s and {name} <b>x'
    expect(tagSpans(t).map((x) => t.slice(x.start, x.end))).toEqual(['⟦F003⟧', '%s', '{name}', '<b>'])
  })
  it('marks only characters past the per-line limit and ignores tokens', () => {
    expect(overflowSpans('abcdef', 4)).toEqual([{ start: 4, end: 6 }])
    expect(overflowSpans('abcd', 4)).toEqual([])
    expect(overflowSpans('⟦F003⟧abcd', 4)).toEqual([])
    expect(overflowSpans('ab\nabcdef', 3)).toEqual([{ start: 6, end: 9 }])
    expect(overflowSpans('abcdef', 0)).toEqual([])
  })
})

describe('run-time slot markers', () => {
  it('{1}, {2} are protected tokens and highlighted in the editor', () => {
    const t = '{1} із {2} енергоуламків зібрано'
    expect(tagsOf(t)).toEqual(['{1}', '{2}'])
    expect(tagSpans(t)).toEqual([{ start: 0, end: 3 }, { start: 7, end: 10 }])
  })
})
