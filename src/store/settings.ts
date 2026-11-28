import { create } from 'zustand'
import { api, inTauri } from '../lib/api'
import type { QaSettings } from '../lib/types'

export type RightTab = 'context' | 'glossary' | 'tm' | 'qa' | 'history'
export type BottomTab = 'errors' | 'warnings' | 'search' | 'journal'

export interface Settings {
  uiScale: number
  editorFontSize: number
  editorFontFamily: string
  fx: boolean
  anim: boolean
  showWhitespace: boolean
  tagDisplay: boolean
  autosave: boolean
  autosaveMs: number
  backupMinutes: number
  backupKeep: number
  qa: QaSettings
  hotkeys: Record<string, string>
  speakerSuffixes: Record<string, string>
  recent: string[]
  sidebarCollapsed: boolean
  rightOpen: boolean
  rightWidth: number
  rightTab: RightTab
  bottomOpen: boolean
  bottomHeight: number
  bottomTab: BottomTab
  editorHeight: number
  columnId: number
  columnStatus: number
  columnSource: number
  lastPage: string
  fonts: number[]
  fontMode: string
  quick: { en: string; ru: string; txt: string; game: string }
  /** the same for lang_english_text_p.xpps (own paths, so the main quick build keeps its settings) */
  quickP: { en: string; ru: string; txt: string; game: string }
}

export const DEFAULT_HOTKEYS: Record<string, string> = {
  save: 'Ctrl+S',
  undo: 'Ctrl+Z',
  redo: 'Ctrl+Y',
  find: 'Ctrl+F',
  replace: 'Ctrl+H',
  confirm: 'Ctrl+Enter',
  nextQa: 'F8',
  gotoId: 'Ctrl+G',
  globalSearch: 'Ctrl+Shift+F',
  nextSegment: 'Ctrl+ArrowDown',
  prevSegment: 'Ctrl+ArrowUp',
  nextUntranslated: 'Ctrl+Shift+ArrowDown',
  copySource: 'Alt+C',
  toggleLock: 'Alt+L',
  togglePin: 'Alt+P',
  toggleRight: 'Ctrl+J',
  toggleBottom: 'Ctrl+K',
}

export const HOTKEY_LABELS: Record<string, string> = {
  save: 'Зберегти',
  undo: 'Скасувати',
  redo: 'Повторити',
  find: 'Пошук у списку',
  replace: 'Пошук і заміна',
  confirm: 'Підтвердити сегмент',
  nextQa: 'Наступна QA-проблема',
  gotoId: 'Перейти до ID',
  globalSearch: 'Глобальний пошук',
  nextSegment: 'Наступний сегмент',
  prevSegment: 'Попередній сегмент',
  nextUntranslated: 'Наступний неперекладений',
  copySource: 'Копіювати оригінал у переклад',
  toggleLock: 'Заблокувати / розблокувати',
  togglePin: 'Закріпити / відкріпити',
  toggleRight: 'Права панель',
  toggleBottom: 'Нижня панель',
}

export const DEFAULTS: Settings = {
  uiScale: 1,
  editorFontSize: 15,
  editorFontFamily: 'system',
  fx: true,
  anim: true,
  showWhitespace: true,
  tagDisplay: true,
  autosave: true,
  autosaveMs: 700,
  backupMinutes: 10,
  backupKeep: 20,
  qa: { maxCharsPerLine: 0, ratioHigh: 2.4, ratioLow: 0.35, glossaryLevel: 'hint', checkPunctuation: true, styleHints: false, userRules: [] },
  hotkeys: DEFAULT_HOTKEYS,
  speakerSuffixes: {},
  recent: [],
  sidebarCollapsed: false,
  rightOpen: true,
  rightWidth: 360,
  rightTab: 'context',
  bottomOpen: true,
  bottomHeight: 150,
  bottomTab: 'errors',
  editorHeight: 232,
  columnId: 78,
  columnStatus: 112,
  columnSource: 0,
  lastPage: 'editor',
  fonts: [0, 1, 6, 3, 4, 5],
  fontMode: 'auto',
  quickP: { en: '', ru: '', txt: '', game: '' },
  quick: { en: '', ru: '', txt: '', game: '' },
}

interface SettingsStore {
  s: Settings
  loaded: boolean
  load: () => Promise<void>
  set: (p: Partial<Settings>) => void
  resetLayout: () => void
  exportJson: () => string
  importJson: (json: string) => void
}

let timer: ReturnType<typeof setTimeout> | undefined

export function applyToDocument(s: Settings) {
  const r = document.documentElement
  r.dataset.fx = s.fx ? 'on' : 'off'
  r.dataset.anim = s.anim ? 'on' : 'off'
  r.style.setProperty('--ui-scale', String(s.uiScale))
  r.style.setProperty('--editor-font', `${s.editorFontSize}px`)
}

export function merge(base: Settings, over: Partial<Settings>): Settings {
  return {
    ...base,
    ...over,
    qa: { ...base.qa, ...(over.qa ?? {}) },
    quick: { ...base.quick, ...(over.quick ?? {}) },
    quickP: { ...base.quickP, ...(over.quickP ?? {}) },
    hotkeys: { ...base.hotkeys, ...(over.hotkeys ?? {}) },
  }
}

export const useSettings = create<SettingsStore>((set, get) => ({
  s: DEFAULTS,
  loaded: false,
  load: async () => {
    try {
      const raw = inTauri() ? await api.settingsLoad() : localStorage.getItem('ss-settings')
      if (raw) set({ s: merge(DEFAULTS, JSON.parse(raw)) })
    } catch {
      /* corrupt settings: keep defaults */
    }
    applyToDocument(get().s)
    set({ loaded: true })
  },
  set: (p) => {
    const s = merge(get().s, p)
    set({ s })
    applyToDocument(s)
    clearTimeout(timer)
    timer = setTimeout(() => {
      const json = JSON.stringify(s)
      if (inTauri()) api.settingsSave(json).catch(() => {})
      else localStorage.setItem('ss-settings', json)
    }, 400)
  },
  resetLayout: () => {
    const d = DEFAULTS
    get().set({ sidebarCollapsed: d.sidebarCollapsed, rightOpen: d.rightOpen, rightWidth: d.rightWidth, rightTab: d.rightTab, bottomOpen: d.bottomOpen, bottomHeight: d.bottomHeight, bottomTab: d.bottomTab, editorHeight: d.editorHeight, columnId: d.columnId, columnStatus: d.columnStatus })
  },
  exportJson: () => JSON.stringify(get().s, null, 2),
  importJson: (json) => {
    const o = JSON.parse(json) as Partial<Settings>
    get().set(merge(DEFAULTS, o))
  },
}))
