import { useEffect } from 'react'

/** Normalised combo string of a keyboard event, e.g. "Ctrl+Shift+F". */
export function comboOf(e: KeyboardEvent | React.KeyboardEvent): string {
  const parts: string[] = []
  if (e.ctrlKey || e.metaKey) parts.push('Ctrl')
  if (e.altKey) parts.push('Alt')
  if (e.shiftKey) parts.push('Shift')
  let k = e.key
  if (k === ' ') k = 'Space'
  if (k.length === 1) k = k.toUpperCase()
  if (['Control', 'Shift', 'Alt', 'Meta'].includes(k)) return parts.join('+')
  parts.push(k)
  return parts.join('+')
}

/** Combinations that belong to the system or to every text editor and must not be re-assigned. */
export const RESERVED = ['Ctrl+C', 'Ctrl+V', 'Ctrl+X', 'Ctrl+A', 'Alt+F4', 'Ctrl+Alt+Delete', 'Ctrl+Shift+Z', 'Ctrl+Backspace', 'Ctrl+Delete', 'Tab', 'Shift+Tab', 'Escape', 'Enter']

export function validateCombo(combo: string, current: Record<string, string>, action: string): string | null {
  if (!combo || combo.endsWith('+')) return 'Потрібна клавіша'
  if (RESERVED.includes(combo)) return 'Ця комбінація зарезервована системою або текстовим редактором'
  const clash = Object.entries(current).find(([a, c]) => a !== action && c === combo)
  if (clash) return `Вже використовується для дії «${clash[0]}»`
  return null
}

export const isTextTarget = (t: EventTarget | null) => {
  const el = t as HTMLElement | null
  if (!el) return false
  const tag = el.tagName
  return tag === 'TEXTAREA' || tag === 'INPUT' || el.isContentEditable
}

/** Lets embedded editors (Monaco) hand app shortcuts to the app before the editor's own key bindings see them. */
export const hotkeyBridge: { handle: ((e: KeyboardEvent) => boolean) | null } = { handle: null }

/** Global shortcuts.  Text-editing combos (undo/redo/…) are left to the text field while it has focus. */
export function useHotkeys(map: Record<string, string>, handlers: Record<string, (e: KeyboardEvent) => void>, nativeInText: string[] = ['undo', 'redo']) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent): boolean => {
      const c = comboOf(e)
      if (!c) return false
      for (const [action, combo] of Object.entries(map)) {
        if (combo !== c) continue
        if (isTextTarget(e.target) && nativeInText.includes(action)) return false
        const h = handlers[action]
        if (h) {
          e.preventDefault()
          h(e)
          return true
        }
      }
      return false
    }
    const listener = (e: KeyboardEvent) => { onKey(e) }
    window.addEventListener('keydown', listener)
    hotkeyBridge.handle = onKey
    return () => {
      window.removeEventListener('keydown', listener)
      if (hotkeyBridge.handle === onKey) hotkeyBridge.handle = null
    }
  }, [map, handlers, nativeInText])
}
