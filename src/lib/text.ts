// Display helpers for game text.  The game text itself is never changed by these helpers: they only
// convert between the stored form and a form the user can see and edit.

const PUA = /[-]/g
const TOKEN = /⟦([0-9A-Fa-f]{4})⟧/g

/** Show private-use codes (style / button icons) as ⟦F003⟧ so they are visible and editable. */
export const toDisplay = (s: string): string => s.replace(PUA, (c) => `⟦${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}⟧`)
/** Inverse of toDisplay. */
export const fromDisplay = (s: string): string => s.replace(TOKEN, (_, h: string) => String.fromCharCode(parseInt(h, 16)))

export const tagToken = (c: string) => `⟦${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}⟧`

const PLACEHOLDER = /%\d*\$?[sdifuxX]|\{[A-Za-z0-9_.]+\}|<[^<>\n]{1,40}>/g

/** Ordered protected tokens of a text (same rule as the Rust QA: PUA codes + placeholders). */
export function tagsOf(s: string): string[] {
  const found: [number, string][] = []
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i)
    if (c >= 0xe000 && c <= 0xf8ff) found.push([i, tagToken(s[i])])
  }
  for (const m of s.matchAll(PLACEHOLDER)) found.push([m.index ?? 0, m[0]])
  found.sort((a, b) => a[0] - b[0])
  return found.map((f) => f[1])
}

export const newlineCount = (s: string) => (s.match(/\n/g) ?? []).length
export const visibleLength = (s: string) => [...s].filter((c) => !/[-]/.test(c)).length

/** One-line preview for table cells: real new-lines shown as ⏎, parts joined with ¶. */
export const preview = (parts: string[]): string => parts.map((p) => toDisplay(p).replace(/\n/g, ' ⏎ ')).join(' ¶ ')

export interface Piece { text: string; kind: 'text' | 'tag' | 'nl' }
/** Split a text into pieces for rendering with highlighted tags and visible line breaks. */
export function pieces(s: string, showWhitespace: boolean): Piece[] {
  const out: Piece[] = []
  const re = /([-])|(%\d*\$?[sdifuxX]|\{[A-Za-z0-9_.]+\}|<[^<>\n]{1,40}>)|(\n)/g
  let last = 0
  for (const m of s.matchAll(re)) {
    const i = m.index ?? 0
    if (i > last) out.push({ text: s.slice(last, i), kind: 'text' })
    if (m[1]) out.push({ text: tagToken(m[1]), kind: 'tag' })
    else if (m[2]) out.push({ text: m[2], kind: 'tag' })
    else out.push({ text: showWhitespace ? '↵\n' : '\n', kind: 'nl' })
    last = i + m[0].length
  }
  if (last < s.length) out.push({ text: s.slice(last), kind: 'text' })
  return out
}

export interface Span { start: number; end: number }
const TAG_SPAN = /⟦[0-9A-Fa-f]{4}⟧|[-]|%\d*\$?[sdifuxX]|\{[A-Za-z0-9_.]+\}|<[^<>\n]{1,40}>/g

/** Character ranges of protected tokens (⟦F003⟧, raw private-use codes, placeholders, <tags>) for editor highlighting. */
export function tagSpans(s: string): Span[] {
  return [...s.matchAll(TAG_SPAN)].map((m) => ({ start: m.index ?? 0, end: (m.index ?? 0) + m[0].length }))
}

/** Per line: the range of characters beyond `limit` visible characters (tokens count as zero width). */
export function overflowSpans(s: string, limit: number): Span[] {
  if (limit <= 0) return []
  const out: Span[] = []
  let lineStart = 0
  for (const line of s.split('\n')) {
    let n = 0
    let i = 0
    while (i < line.length) {
      const tok = /^⟦[0-9A-Fa-f]{4}⟧/.exec(line.slice(i, i + 6))
      if (tok) { i += tok[0].length; continue }
      const c = line.charCodeAt(i)
      if (!(c >= 0xe000 && c <= 0xf8ff)) {
        n++
        if (n > limit) { out.push({ start: lineStart + i, end: lineStart + line.length }); break }
      }
      i++
    }
    lineStart += line.length + 1
  }
  return out
}
