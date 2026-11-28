import { create } from 'zustand'
import { api } from '../../lib/api'
import type { SegDetail, SegRow } from '../../lib/types'
import { useApp } from '../../store/app'
import { useSettings } from '../../store/settings'

/**
 * Details of the selected segment (neighbours, glossary hits, TM matches, QA).  ONE fetch per selection is
 * shared by the editor and the right panel; rapid selection changes (holding an arrow key) are coalesced
 * and answers for an outdated selection are dropped.
 */
interface DetailStore {
  detail: SegDetail | null
  load: (id: number | null) => void
  reload: () => void
  patchRow: (row: SegRow) => void
}

let timer: ReturnType<typeof setTimeout> | undefined
let seq = 0

export const useDetail = create<DetailStore>((set, get) => ({
  detail: null,
  load: (id) => {
    clearTimeout(timer)
    if (id == null) {
      seq++
      set({ detail: null })
      return
    }
    timer = setTimeout(async () => {
      const mine = ++seq
      try {
        const d = await api.segment(id, useSettings.getState().s.qa)
        if (mine === seq && useApp.getState().selectedId === id) set({ detail: d })
      } catch (e) {
        if (mine === seq) useApp.getState().toast('err', (e as Error).message)
      }
    }, 20)
  },
  reload: () => get().load(useApp.getState().selectedId),
  patchRow: (row) => {
    const d = get().detail
    if (d && d.row.id === row.id) set({ detail: { ...d, row } })
  },
}))

// follow the selection (and re-fetch after every successful save: QA / TM / glossary may change)
let lastSel: number | null = null
let lastSaved = 0
useApp.subscribe((s) => {
  if (s.selectedId !== lastSel) {
    lastSel = s.selectedId
    useDetail.getState().load(s.selectedId)
  } else if (s.lastSaved !== lastSaved) {
    lastSaved = s.lastSaved
    useDetail.getState().load(s.selectedId)
  }
})
