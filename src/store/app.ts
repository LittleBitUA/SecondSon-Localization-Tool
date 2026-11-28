import { create } from 'zustand'
import { api } from '../lib/api'
import type { ProjectInfo, QaIssue, SaveReq, SegQuery, SegRow, Stats } from '../lib/types'
import { useSettings } from './settings'

export type PageId = 'overview' | 'editor' | 'files' | 'glossary' | 'tm' | 'qa' | 'search' | 'stats' | 'history' | 'fonts' | 'export' | 'settings'

export interface Filters {
  statuses: number[]
  category: string | null
  prefix: string | null
  text: string
  sort: string | null
  desc: boolean
  onlyPinned: boolean
  onlyCommented: boolean
  onlyLocked: boolean
}
export const NO_FILTERS: Filters = { statuses: [], category: null, prefix: null, text: '', sort: null, desc: false, onlyPinned: false, onlyCommented: false, onlyLocked: false }

export interface Toast { id: number; kind: 'ok' | 'err' | 'info' | 'warn'; text: string }
export interface LogEntry { id: number; ts: number; level: 'info' | 'ok' | 'warn' | 'err'; text: string }
interface Change { id: number; before: { target: string[]; status: number }; after: { target: string[]; status: number } }

export type SaveState = 'saved' | 'saving' | 'unsaved' | 'error'

interface AppStore {
  project: ProjectInfo | null
  setProject: (p: ProjectInfo | null) => void
  /** replace the project info without resetting selection / filters (after relinking files) */
  patchProject: (p: ProjectInfo) => void
  relinkOpen: boolean
  langsOpen: boolean
  setLangsOpen: (o: boolean) => void
  setRelinkOpen: (o: boolean) => void
  page: PageId
  setPage: (p: PageId) => void
  filters: Filters
  setFilters: (f: Partial<Filters>) => void
  resetFilters: () => void
  listVersion: number
  bump: () => void
  selectedId: number | null
  selection: number[]
  select: (id: number | null, mode?: 'single' | 'toggle' | 'range', visibleIds?: number[]) => void
  scrollTo: { id: number; n: number } | null
  gotoSegment: (id: number) => Promise<void>
  saveState: SaveState
  setSaveState: (s: SaveState) => void
  lastSaved: number
  commit: (id: number, req: SaveReq, label?: string) => Promise<SegRow | null>
  undoStack: Change[]
  redoStack: Change[]
  undo: () => Promise<void>
  redo: () => Promise<void>
  qa: QaIssue[]
  qaRunning: boolean
  qaStale: boolean
  runQa: () => Promise<void>
  stats: Stats | null
  /** `full` also counts words (reads all texts) — only for the overview / statistics pages */
  refreshStats: (full?: boolean) => Promise<void>
  toasts: Toast[]
  toast: (kind: Toast['kind'], text: string) => void
  dismissToast: (id: number) => void
  log: LogEntry[]
  journal: (level: LogEntry['level'], text: string) => void
  query: () => SegQuery
}

let seq = 1

export const useApp = create<AppStore>((set, get) => ({
  project: null,
  setProject: (p) => set({ project: p, selectedId: null, selection: [], undoStack: [], redoStack: [], qa: [], qaStale: true, stats: null, filters: NO_FILTERS, listVersion: get().listVersion + 1 }),
  patchProject: (p) => set({ project: p }),
  relinkOpen: false,
  langsOpen: false,
  setLangsOpen: (langsOpen) => set({ langsOpen }),
  setRelinkOpen: (relinkOpen) => set({ relinkOpen }),
  page: 'overview',
  setPage: (page) => {
    set({ page })
    useSettings.getState().set({ lastPage: page })
  },
  filters: NO_FILTERS,
  setFilters: (f) => set({ filters: { ...get().filters, ...f }, listVersion: get().listVersion + 1 }),
  resetFilters: () => set({ filters: NO_FILTERS, listVersion: get().listVersion + 1 }),
  listVersion: 0,
  bump: () => set({ listVersion: get().listVersion + 1 }),
  selectedId: null,
  selection: [],
  select: (id, mode = 'single', visibleIds = []) => {
    if (id == null) return set({ selectedId: null, selection: [] })
    const cur = get().selection
    if (mode === 'toggle') {
      const s = cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id]
      set({ selectedId: id, selection: s })
    } else if (mode === 'range' && get().selectedId != null && visibleIds.length) {
      const a = visibleIds.indexOf(get().selectedId as number)
      const b = visibleIds.indexOf(id)
      if (a >= 0 && b >= 0) set({ selection: visibleIds.slice(Math.min(a, b), Math.max(a, b) + 1), selectedId: id })
      else set({ selectedId: id, selection: [id] })
    } else set({ selectedId: id, selection: [id] })
  },
  scrollTo: null,
  gotoSegment: async (id) => {
    const q = get().query()
    let pos = await api.position(q, id).catch(() => null)
    if (pos == null) {
      get().resetFilters()
      pos = await api.position({ limit: 1 }, id).catch(() => null)
    }
    set({ page: 'editor', selectedId: id, selection: [id], scrollTo: { id, n: (get().scrollTo?.n ?? 0) + 1 } })
  },
  saveState: 'saved',
  setSaveState: (saveState) => set({ saveState }),
  lastSaved: 0,
  commit: async (id, req, label) => {
    try {
      set({ saveState: 'saving' })
      const cached = (await import('../features/editor/detailStore')).useDetail.getState().detail
      const before = cached && cached.row.id === id ? cached.row : await api.segment(id, useSettings.getState().s.qa).then((d) => d.row).catch(() => null)
      const row = await api.save(id, req)
      if (before && (req.target || req.status != null)) {
        const ch: Change = { id, before: { target: before.target, status: before.status }, after: { target: row.target, status: row.status } }
        if (ch.before.status !== ch.after.status || ch.before.target.join('\u0000') !== ch.after.target.join('\u0000')) {
          set({ undoStack: [...get().undoStack.slice(-199), ch], redoStack: [] })
        }
      }
      set({ saveState: 'saved', lastSaved: Date.now(), qaStale: true })
      if (label) get().journal('info', `${label}: ${row.key}`)
      return row
    } catch (e) {
      set({ saveState: 'error' })
      get().toast('err', (e as Error).message)
      return null
    }
  },
  undoStack: [],
  redoStack: [],
  undo: async () => {
    const st = get().undoStack
    const ch = st[st.length - 1]
    if (!ch) return
    set({ undoStack: st.slice(0, -1) })
    await api.save(ch.id, { target: ch.before.target, status: ch.before.status })
    set({ redoStack: [...get().redoStack, ch], listVersion: get().listVersion + 1, qaStale: true })
    get().journal('info', `Скасовано зміну сегмента ${ch.id}`)
  },
  redo: async () => {
    const st = get().redoStack
    const ch = st[st.length - 1]
    if (!ch) return
    set({ redoStack: st.slice(0, -1) })
    await api.save(ch.id, { target: ch.after.target, status: ch.after.status })
    set({ undoStack: [...get().undoStack, ch], listVersion: get().listVersion + 1, qaStale: true })
    get().journal('info', `Повторено зміну сегмента ${ch.id}`)
  },
  qa: [],
  qaRunning: false,
  qaStale: true,
  runQa: async () => {
    if (!get().project) return
    set({ qaRunning: true })
    try {
      const t0 = performance.now()
      const issues = await api.qaRun(useSettings.getState().s.qa)
      set({ qa: issues, qaStale: false })
      get().journal('ok', `QA: ${issues.length} зауважень за ${Math.round(performance.now() - t0)} мс`)
    } catch (e) {
      get().toast('err', (e as Error).message)
    } finally {
      set({ qaRunning: false })
    }
  },
  stats: null,
  refreshStats: async (full = false) => {
    if (!get().project) return
    try {
      const fresh = await api.stats(full)
      const old = get().stats
      // a fast refresh keeps the last known word counts instead of showing zeros
      set({ stats: !full && old ? { ...fresh, wordsEn: old.wordsEn, wordsUa: old.wordsUa, charsEn: old.charsEn, charsUa: old.charsUa, byPrefix: old.byPrefix } : fresh })
    } catch {
      /* no project */
    }
  },
  toasts: [],
  toast: (kind, text) => {
    const id = seq++
    set({ toasts: [...get().toasts, { id, kind, text }] })
    setTimeout(() => get().dismissToast(id), kind === 'err' ? 8000 : 3500)
  },
  dismissToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
  log: [],
  journal: (level, text) => set({ log: [{ id: seq++, ts: Date.now(), level, text }, ...get().log].slice(0, 500) }),
  query: () => {
    const f = get().filters
    return {
      statuses: f.statuses,
      category: f.category,
      prefix: f.prefix,
      text: f.text || null,
      sort: f.sort,
      desc: f.desc,
      onlyPinned: f.onlyPinned,
      onlyCommented: f.onlyCommented,
      onlyLocked: f.onlyLocked,
    }
  },
}))
