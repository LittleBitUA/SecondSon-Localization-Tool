import { useCallback, useEffect, useRef, useState } from 'react'
import { api } from '../../lib/api'
import type { SegQuery, SegRow } from '../../lib/types'

const PAGE = 120

/**
 * Windowed access to a (possibly huge) filtered segment list.  Only the pages the table is looking at
 * are fetched from SQLite; nothing but the visible rows lives in the DOM.
 */
export function useSegmentWindow(query: SegQuery, version: number, enabled: boolean) {
  const [total, setTotal] = useState(0)
  const [, force] = useState(0)
  const cache = useRef(new Map<number, SegRow[]>())
  const inflight = useRef(new Set<number>())
  const gen = useRef(0)
  const qref = useRef(query)
  qref.current = query

  useEffect(() => {
    if (!enabled) return
    gen.current++
    const g = gen.current
    cache.current = new Map()
    inflight.current = new Set()
    api.segments({ ...query, offset: 0, limit: PAGE }).then((p) => {
      if (g !== gen.current) return
      cache.current.set(0, p.rows)
      setTotal(p.total)
      force((x) => x + 1)
    }).catch(() => {})
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [JSON.stringify(query), version, enabled])

  const ensure = useCallback((from: number, to: number) => {
    const g = gen.current
    for (let p = Math.floor(from / PAGE); p <= Math.floor(Math.max(from, to) / PAGE); p++) {
      if (cache.current.has(p) || inflight.current.has(p)) continue
      inflight.current.add(p)
      api.segments({ ...qref.current, offset: p * PAGE, limit: PAGE, skipTotal: true }).then((r) => {
        if (g !== gen.current) return
        cache.current.set(p, r.rows)
        inflight.current.delete(p)
        force((x) => x + 1)
      }).catch(() => inflight.current.delete(p))
    }
  }, [])

  const getRow = useCallback((i: number): SegRow | undefined => cache.current.get(Math.floor(i / PAGE))?.[i % PAGE], [])
  const patchRow = useCallback((row: SegRow) => {
    for (const rows of cache.current.values()) {
      const k = rows.findIndex((r) => r.id === row.id)
      if (k >= 0) rows[k] = row
    }
    force((x) => x + 1)
  }, [])
  const findRow = useCallback((id: number): SegRow | undefined => {
    for (const rows of cache.current.values()) {
      const r = rows.find((x) => x.id === id)
      if (r) return r
    }
    return undefined
  }, [])
  /** ids of all rows currently cached, in order (for range selection / keyboard navigation) */
  const loadedIds = useCallback((): number[] => {
    const out: number[] = []
    Array.from(cache.current.keys()).sort((a, b) => a - b).forEach((p) => cache.current.get(p)!.forEach((r) => out.push(r.id)))
    return out
  }, [])
  return { total, getRow, ensure, patchRow, loadedIds, findRow }
}
