// Mirrors of the Rust structs (serde camelCase).
export const STATUS = { UNTRANSLATED: 0, DRAFT: 1, TRANSLATED: 2, NEEDS_REVIEW: 3, EDITED: 4, CONFIRMED: 5, QUERY: 6 } as const

export interface SegRow {
  id: number; ord: number; category: string; key: string; keys: string[]; prefix: string; repeat: number
  source: string[]; target: string[]; status: number; locked: boolean; pinned: boolean
  comment: string; context: string; updatedAt: number
}
export interface SegQuery {
  offset?: number; limit?: number; statuses?: number[]; category?: string | null; prefix?: string | null
  text?: string | null; onlyPinned?: boolean; onlyCommented?: boolean; onlyLocked?: boolean; onlyChanged?: boolean
  ids?: number[] | null; sort?: string | null; desc?: boolean; skipTotal?: boolean
}
export interface SegPage { rows: SegRow[]; total: number }
export interface SaveReq {
  target?: string[]; status?: number; comment?: string; locked?: boolean; pinned?: boolean; context?: string; batch?: number
}
export interface HistoryRow {
  id: number; segmentId: number; key: string; batch: number; ts: number
  oldTarget: string[]; newTarget: string[]; oldStatus: number; newStatus: number; note: string
}
export interface GlossaryEntry {
  id: number; en: string; ua: string; category: string; context: string; comment: string
  approved: boolean; source: string; variants: string
}
export interface TmMatch { id: number; src: string; tgt: string; score: number; segmentId: number }
export type QaLevel = 'critical' | 'error' | 'warning' | 'hint'
export interface QaIssue {
  segmentId: number; key: string; level: QaLevel; code: string; message: string; suggestion: string | null; part: number | null
}
export interface UserRule { bad: string; good: string; note: string }
export interface QaSettings {
  maxCharsPerLine: number; ratioHigh: number; ratioLow: number
  /** dictionary recommendations: off | hint | warning */
  glossaryLevel: 'off' | 'hint' | 'warning'
  checkPunctuation: boolean
  /** opinions about style (apostrophe, dots, ellipsis, quotes): off by default */
  styleHints: boolean
  userRules: UserRule[]
}
export interface Hit { segmentId: number; key: string; field: string; text: string }
export interface ReplaceItem { segmentId: number; key: string; before: string[]; after: string[] }
export interface SearchOpts {
  query: string; regex?: boolean; caseSensitive?: boolean; wholeWord?: boolean; fields?: string[]
  onlyUntranslated?: boolean; onlyUnconfirmed?: boolean; prefix?: string | null; limit?: number
}
export interface PrefixStat { prefix: string; total: number; translated: number; edited: number; confirmed: number }
export interface Stats {
  total: number; counted: number; untranslated: number; draft: number; translated: number; needsReview: number
  edited: number; confirmed: number; query: number; locked: number
  translatedPct: number; editedPct: number; confirmedPct: number
  wordsEn: number; wordsUa: number; charsEn: number; charsUa: number; byPrefix: PrefixStat[]
}
export interface PrefixInfo { prefix: string; total: number; translated: number }
export interface ProjectInfo {
  name: string; dbPath: string; enPath: string; ruPath: string; gamePath: string; pTxtPath: string; pSectionGroups: number
  total: number; prefixes: PrefixInfo[]; sourceSha256: string
  enOk: boolean; ruOk: boolean; gameOk: boolean
}
export interface SegDetail { row: SegRow; neighbours: SegRow[]; glossary: GlossaryEntry[]; tm: TmMatch[]; qa: QaIssue[] }
export interface ImportResult {
  changedGroups: number; changedEntries: number; unchanged: number; errors: string[]; warnings: string[]; batch: number
}
export interface BuildReport {
  ok: boolean; sha256Output: string; sizeOutput: number; steps: string[]; checks: string[]; errors: string[]; warnings: string[]
}
export interface BuildResult { report: BuildReport; outPath: string; installedTo: string | null; gameBackup: string | null; extraInstalled: string[]; pResult?: BuildResult | null; pError?: string | null }
export interface BuildOpts { fonts: number[]; fontMode: string; install: boolean; confirmOverwrite: boolean; enPPath?: string | null; pTxtPath?: string | null }
export interface GlossaryProblems { duplicates: number[][]; conflicts: number[][] }

export interface FontInfo { id: number; lineHeight: number; glyphCount: number; atlasWidth: number; atlasHeight: number; mips: number }
export interface GlyphInfo { cp: number; x: number; y: number; w: number; h: number; xoff: number; yoff: number; adv: number; channel: number; hasKern: boolean }
export interface AtlasPng { width: number; height: number; dataUrl: string }
export interface GlyphEdit { font: number; cp: number; x?: number | null; y?: number | null; w?: number | null; h?: number | null; xoff?: number | null; yoff?: number | null; adv?: number | null }
export interface FontEdits { glyphEdits: GlyphEdit[]; extraAliases: [number, number, number][] }

export interface LangFile { code: string; path: string; size: number }
export interface LangResult { code: string; outPath: string; matched: number; missing: number; error: string | null }

/** A game folder found automatically (…/CUSAxxxxx/art/cache with a lang_english_text.xpps). */
export interface GameDir { path: string; cusa: string; game: string; matches: boolean }
