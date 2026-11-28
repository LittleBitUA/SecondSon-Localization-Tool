import { describe, expect, it } from 'vitest'
import { comboOf, validateCombo } from './hotkeys'
import { DEFAULT_HOTKEYS, merge, DEFAULTS } from '../store/settings'

const ev = (o: Partial<KeyboardEvent>) => ({ ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, key: 'a', ...o }) as KeyboardEvent

describe('hotkeys', () => {
  it('normalises combos', () => {
    expect(comboOf(ev({ ctrlKey: true, key: 's' }))).toBe('Ctrl+S')
    expect(comboOf(ev({ ctrlKey: true, shiftKey: true, key: 'f' }))).toBe('Ctrl+Shift+F')
    expect(comboOf(ev({ key: 'F8' }))).toBe('F8')
    expect(comboOf(ev({ ctrlKey: true, key: 'Enter' }))).toBe('Ctrl+Enter')
    expect(comboOf(ev({ ctrlKey: true, key: 'Control' }))).toBe('Ctrl')
  })
  it('rejects reserved and duplicate combos', () => {
    expect(validateCombo('Ctrl+C', DEFAULT_HOTKEYS, 'save')).toMatch(/зарезервована/)
    expect(validateCombo('Ctrl+Z', DEFAULT_HOTKEYS, 'save')).toMatch(/Вже використовується/)
    expect(validateCombo('Ctrl+Z', DEFAULT_HOTKEYS, 'undo')).toBeNull()
    expect(validateCombo('Alt+Q', DEFAULT_HOTKEYS, 'save')).toBeNull()
  })
  it('has the required default shortcuts and no duplicates', () => {
    expect(DEFAULT_HOTKEYS).toMatchObject({ save: 'Ctrl+S', undo: 'Ctrl+Z', redo: 'Ctrl+Y', find: 'Ctrl+F', replace: 'Ctrl+H', confirm: 'Ctrl+Enter', nextQa: 'F8', gotoId: 'Ctrl+G', globalSearch: 'Ctrl+Shift+F' })
    const v = Object.values(DEFAULT_HOTKEYS)
    expect(new Set(v).size).toBe(v.length)
  })
})

describe('settings', () => {
  it('merges partial saved settings over defaults', () => {
    const m = merge(DEFAULTS, { uiScale: 1.2, hotkeys: { save: 'Ctrl+Alt+S' } } as never)
    expect(m.uiScale).toBe(1.2)
    expect(m.hotkeys.save).toBe('Ctrl+Alt+S')
    expect(m.hotkeys.undo).toBe('Ctrl+Z')
    expect(m.qa.ratioHigh).toBe(DEFAULTS.qa.ratioHigh)
  })
})
