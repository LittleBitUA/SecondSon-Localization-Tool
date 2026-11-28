import * as CM from '@radix-ui/react-context-menu'
import { useVirtualizer } from '@tanstack/react-virtual'
import clsx from 'clsx'
import { AlertTriangle, ArrowDown, ArrowUp, Filter, Lock, MessageSquare, Pin, Search, X } from 'lucide-react'
import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api } from '../../lib/api'
import { STATUSES, statusDef } from '../../lib/status'
import { preview } from '../../lib/text'
import type { SegRow } from '../../lib/types'
import { useApp } from '../../store/app'
import { useSettings } from '../../store/settings'
import { Button, Empty, selectCls, inputCls } from '../../components/ui'
import { bus } from './bus'
import { StatusDot } from './StatusBadge'
import { useSegmentWindow } from './useWindow'

const ROW_H = 46

export const tableApi: { patch: ((r: SegRow) => void) | null; loadedIds: (() => number[]) | null; total: number } = { patch: null, loadedIds: null, total: 0 }

export function SegmentTable() {
  // narrow subscriptions: only what the table really renders (a selection change must not repaint everything)
  const project = useApp((x) => x.project)
  const filters = useApp((x) => x.filters)
  const listVersion = useApp((x) => x.listVersion)
  const selection = useApp((x) => x.selection)
  const selectedId = useApp((x) => x.selectedId)
  const qaIssues = useApp((x) => x.qa)
  const scrollTo = useApp((x) => x.scrollTo)
  const columnId = useSettings((x) => x.s.columnId)
  const columnStatus = useSettings((x) => x.s.columnStatus)
  const act = useApp.getState()
  const query = useMemo(() => act.query(), [filters]) // eslint-disable-line react-hooks/exhaustive-deps
  const { total, getRow, ensure, patchRow, loadedIds, findRow } = useSegmentWindow(query, listVersion, !!project)
  const scroller = useRef<HTMLDivElement>(null)
  const [menuRow, setMenuRow] = useState<SegRow | null>(null)
  tableApi.patch = patchRow
  tableApi.loadedIds = loadedIds
  tableApi.total = total

  const virt = useVirtualizer({ count: total, getScrollElement: () => scroller.current, estimateSize: () => ROW_H, overscan: 14 })
  const items = virt.getVirtualItems()
  useEffect(() => {
    if (items.length) ensure(items[0].index, items[items.length - 1].index)
  }, [items, ensure])

  // jump to a segment requested elsewhere (QA list, search, history…)
  useEffect(() => {
    if (!scrollTo) return
    let dead = false
    api.position(act.query(), scrollTo.id).then((pos) => {
      if (!dead && pos != null) virt.scrollToIndex(pos, { align: 'center' })
    }).catch(() => {})
    return () => { dead = true }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scrollTo?.n])

  const qaLevel = useMemo(() => {
    const m = new Map<number, string>()
    const rank: Record<string, number> = { critical: 3, error: 3, warning: 2, hint: 1 }
    for (const q of qaIssues) if ((rank[q.level] ?? 0) > (rank[m.get(q.segmentId) ?? ''] ?? 0)) m.set(q.segmentId, q.level)
    return m
  }, [qaIssues])

  const onSelectRow = useCallback((id: number, mode: 'single' | 'toggle' | 'range') => useApp.getState().select(id, mode, loadedIds()), [loadedIds])

  const move = (delta: number) => {
    const ids = loadedIds()
    const cur = ids.indexOf(selectedId ?? -1)
    const next = ids[Math.max(0, Math.min(ids.length - 1, (cur < 0 ? 0 : cur) + delta))]
    if (next != null) { act.select(next); const idx = Math.max(0, cur) + delta; virt.scrollToIndex(Math.max(0, Math.min(total - 1, idx))) }
  }

  const sortHeader = (col: string, label: string, cls = '') => (
    <button className={clsx('flex items-center gap-1 text-left hover:text-fg', cls)} onClick={() => act.setFilters({ sort: col, desc: filters.sort === col ? !filters.desc : false })} aria-label={`Сортувати: ${label}`}>
      {label}
      {filters.sort === col && (filters.desc ? <ArrowDown size={12} className="text-accent" /> : <ArrowUp size={12} className="text-accent" />)}
    </button>
  )

  const f = filters
  const anyFilter = f.statuses.length || f.category || f.prefix || f.text || f.onlyPinned || f.onlyCommented || f.onlyLocked

  const grid = `${columnId}px ${columnStatus}px minmax(0,1fr) minmax(0,1fr) 54px`

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* filter bar */}
      <div className="flex items-center gap-2 border-b border-border p-2">
        <select className={selectCls + ' w-[150px]'} value={f.category ?? ''} onChange={(e) => act.setFilters({ category: e.target.value || null })} aria-label="Тип сегмента">
          <option value="">Усі сегменти</option>
          <option value="UI">Інтерфейс (UI)</option>
          <option value="Subtitle">Субтитри</option>
        </select>
        <select className={selectCls + ' w-[170px]'} value={f.statuses.length === 1 ? String(f.statuses[0]) : f.statuses.length ? 'multi' : ''} onChange={(e) => { const v = e.target.value; act.setFilters({ statuses: v === '' ? [] : v === 'open' ? [0, 1, 3, 6] : [Number(v)] }) }} aria-label="Статус">
          <option value="">Усі статуси</option>
          <option value="open">Відкриті (нові, чернетки, питання)</option>
          {f.statuses.length > 1 && <option value="multi" disabled>Вибір…</option>}
          {STATUSES.map((st) => <option key={st.id} value={st.id}>{st.label}</option>)}
        </select>
        <div className="relative flex-1">
          <Search size={14} className="pointer-events-none absolute left-2.5 top-3 text-muted" />
          <input id="segment-search" className={inputCls + ' pl-8'} placeholder="Пошук за ID, оригіналом і перекладом…" value={f.text} onChange={(e) => act.setFilters({ text: e.target.value })} />
          {f.text && <button className="absolute right-2 top-2.5 text-muted hover:text-fg" onClick={() => act.setFilters({ text: '' })} aria-label="Очистити"><X size={14} /></button>}
        </div>
        <Toggle on={f.onlyPinned} onClick={() => act.setFilters({ onlyPinned: !f.onlyPinned })} label="Закріплені"><Pin size={14} /></Toggle>
        <Toggle on={f.onlyCommented} onClick={() => act.setFilters({ onlyCommented: !f.onlyCommented })} label="З коментарями"><MessageSquare size={14} /></Toggle>
        <Toggle on={f.onlyLocked} onClick={() => act.setFilters({ onlyLocked: !f.onlyLocked })} label="Заблоковані"><Lock size={14} /></Toggle>
        {anyFilter ? <Button size="sm" variant="ghost" onClick={act.resetFilters}><Filter size={13} /> Скинути</Button> : null}
      </div>
      {/* header */}
      <div className="grid items-center border-b border-border bg-surface px-3 py-2 text-[12px] font-medium text-fg2" style={{ gridTemplateColumns: grid }}>
        {sortHeader('id', 'ID')}
        {sortHeader('status', 'Статус')}
        {sortHeader('source', 'Оригінал (EN)')}
        {sortHeader('target', 'Переклад (UA)')}
        <span className="text-center">QA</span>
      </div>
      {/* body */}
      <CM.Root>
      <CM.Trigger asChild>
      <div
        ref={scroller}
        onContextMenu={(e) => { const el = (e.target as HTMLElement).closest('[data-row-id]') as HTMLElement | null; const r = el ? findRow(Number(el.dataset.rowId)) : undefined; if (r) setMenuRow(r); else e.preventDefault() }}
        tabIndex={0}
        className="min-h-0 flex-1 overflow-auto outline-none"
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown') { e.preventDefault(); move(1) }
          else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1) }
          else if (e.key === 'PageDown') { e.preventDefault(); move(10) }
          else if (e.key === 'PageUp') { e.preventDefault(); move(-10) }
          else if (e.key === 'Enter') { e.preventDefault(); bus.emit('focus-editor') }
        }}
        role="grid"
        aria-rowcount={total}
        aria-label="Сегменти"
      >
        {total === 0 ? (
          <Empty icon={<Search size={28} />} title={anyFilter ? 'Нічого не знайдено' : 'У проєкті немає сегментів'}>
            {anyFilter ? 'Змініть або скиньте фільтри.' : 'Створіть проєкт із файлів гри.'}
          </Empty>
        ) : (
          <div style={{ height: virt.getTotalSize(), position: 'relative' }}>
            {items.map((vi) => {
              const row = getRow(vi.index)
              return (
                <div key={vi.key} style={{ position: 'absolute', top: 0, left: 0, width: '100%', height: ROW_H, transform: `translateY(${vi.start}px)` }}>
                  {row ? (
                    <Row row={row} grid={grid} selected={selection.includes(row.id)} primary={selectedId === row.id} qa={qaLevel.get(row.id)} onSelect={onSelectRow} />
                  ) : (
                    <div className="h-full animate-pulse px-3 py-3"><div className="h-3 w-1/3 rounded bg-elevated" /></div>
                  )}
                </div>
              )
            })}
          </div>
        )}
      </div>
      </CM.Trigger>
      {menuRow && <RowMenu row={menuRow} />}
      </CM.Root>
    </div>
  )
}

function Toggle({ on, onClick, label, children }: { on: boolean; onClick: () => void; label: string; children: React.ReactNode }) {
  return (
    <button onClick={onClick} aria-pressed={on} title={label} aria-label={label} className={clsx('flex h-9 w-9 items-center justify-center rounded-md border transition-colors', on ? 'border-accent bg-accent/20 text-accent' : 'border-border bg-elevated text-fg2 hover:text-fg')}>{children}</button>
  )
}

const Row = memo(function Row({ row, grid, selected, primary, qa, onSelect }: { row: SegRow; grid: string; selected: boolean; primary: boolean; qa?: string; onSelect: (id: number, m: 'single' | 'toggle' | 'range') => void }) {
  const untouched = row.status === 0
  return (
        <div
          role="row"
          data-row-id={row.id}
          aria-selected={selected}
          onClick={(e) => onSelect(row.id, e.shiftKey ? 'range' : e.ctrlKey || e.metaKey ? 'toggle' : 'single')}
          onDoubleClick={() => bus.emit('focus-editor')}
          className={clsx('grid h-full cursor-default items-center border-b border-border/60 px-3 text-[13px] transition-colors', selected ? 'row-selected' : 'hover:bg-elevated/60', primary && 'font-medium')}
          style={{ gridTemplateColumns: grid }}
        >
          <span className="flex items-center gap-1.5 font-mono text-[12px] text-fg2">
            {row.id}
            {row.pinned && <Pin size={11} className="text-accent" />}
            {row.locked && <Lock size={11} className="text-muted" />}
          </span>
          <span className="flex"><StatusDot status={row.status} /></span>
          <span className="line-clamp-2 pr-3 text-fg2 leading-[1.25]">{preview(row.source)}</span>
          <span className={clsx('line-clamp-2 pr-3 leading-[1.25]', untouched ? 'text-muted' : 'text-fg')}>{untouched ? '' : preview(row.target)}</span>
          <span className="flex items-center justify-center gap-1">
            {qa && <AlertTriangle size={14} className={qa === 'hint' ? 'text-info' : qa === 'warning' ? 'text-warn' : 'text-err'} />}
            {row.comment && <MessageSquare size={13} className="text-accent" />}
          </span>
        </div>
  )
})

/** ONE context menu for the whole table (instead of one Radix menu per row): rows stay cheap to mount. */
function RowMenu({ row }: { row: SegRow }) {
  const app = useApp.getState()
  const itemCls = 'cursor-default rounded px-2.5 py-1.5 text-[13px] outline-none data-[highlighted]:bg-accent/20'
  const setStatus = async (st: number) => {
    const sel = useApp.getState().selection
    const ids = sel.includes(row.id) && sel.length > 1 ? sel : [row.id]
    await api.bulk(ids, { status: st })
    app.bump(); app.refreshStats()
  }
  const targets = () => { const sel = useApp.getState().selection; return sel.includes(row.id) ? sel : [row.id] }
  return (
    <CM.Portal>
      <CM.Content className="z-[120] min-w-[220px] rounded-lg border border-border bg-elevated p-1 shadow-2xl">
        <CM.Sub>
          <CM.SubTrigger className="flex cursor-default items-center justify-between rounded px-2.5 py-1.5 text-[13px] outline-none data-[highlighted]:bg-accent/20">Статус ▸</CM.SubTrigger>
          <CM.Portal>
            <CM.SubContent className="z-[130] min-w-[200px] rounded-lg border border-border bg-elevated p-1 shadow-2xl">
              {STATUSES.map((st) => (
                <CM.Item key={st.id} onSelect={() => setStatus(st.id)} className={'flex items-center gap-2 ' + itemCls}><StatusDot status={st.id} size={13} />{st.label}</CM.Item>
              ))}
            </CM.SubContent>
          </CM.Portal>
        </CM.Sub>
        <CM.Item className={itemCls} onSelect={async () => { await api.copySource(targets()); app.bump(); app.refreshStats() }}>Копіювати оригінал у переклад</CM.Item>
        <CM.Item className={itemCls} onSelect={async () => { await api.save(row.id, { pinned: !row.pinned }); app.bump() }}>{row.pinned ? 'Відкріпити' : 'Закріпити'}</CM.Item>
        <CM.Item className={itemCls} onSelect={async () => { await api.save(row.id, { locked: !row.locked }); app.bump(); app.refreshStats() }}>{row.locked ? 'Розблокувати' : 'Заблокувати'}</CM.Item>
        <CM.Separator className="my-1 h-px bg-border" />
        <CM.Item className={itemCls} onSelect={() => navigator.clipboard?.writeText(row.key)}>Копіювати ID</CM.Item>
        <CM.Item className={itemCls} onSelect={() => { useApp.getState().setFilters({ text: row.source.join(' ').slice(0, 60) }) }}>Знайти однакові репліки</CM.Item>
      </CM.Content>
    </CM.Portal>
  )
}
