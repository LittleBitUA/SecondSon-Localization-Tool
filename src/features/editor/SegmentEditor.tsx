import clsx from 'clsx'
import { AlertTriangle, Check, Copy, Lock, Pin, RotateCcw, Unlock } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { api } from '../../lib/api'
import { STATUSES } from '../../lib/status'
import { fromDisplay, preview, tagsOf, toDisplay, visibleLength } from '../../lib/text'
import type { SegDetail } from '../../lib/types'
import { STATUS } from '../../lib/types'
import { useApp } from '../../store/app'
import { useSettings } from '../../store/settings'
import { Button, Empty, IconButton, selectCls } from '../../components/ui'
import { bus } from './bus'
import { StatusDot } from './StatusBadge'
import { MonacoText, type MonacoHandle } from './MonacoText'
import { tableApi } from './SegmentTable'
import { useDetail } from './detailStore'

type Tab = 'edit' | 'neighbours' | 'comments'

/** lets global shortcuts save the current draft before they change the selection */
export const editorApi: { flush: () => Promise<boolean> } = { flush: async () => true }

export function SegmentEditor() {
  const app = useApp.getState() // stable action functions only; reactive values come from selectors
  const id = useApp((x) => x.selectedId)
  const lastSaved = useApp((x) => x.lastSaved)
  const s = useSettings((x) => x.s)
  const [tab, setTab] = useState<Tab>('edit')
  const sharedDetail = useDetail((x) => x.detail)
  const detail: SegDetail | null = sharedDetail && sharedDetail.row.id === id ? sharedDetail : null
  const setDetail = (fn: (d: SegDetail | null) => SegDetail | null) => { const n = fn(detail); if (n) useDetail.getState().patchRow(n.row) }
  const [loaded, setLoaded] = useState<number | null>(null)
  const [tok, setTok] = useState(0)
  const [draft, setDraft] = useState<string[]>([])
  const [dirty, setDirty] = useState(false)
  const [comment, setComment] = useState('')
  const areas = useRef<(MonacoHandle | null)[]>([])
  const lastFocus = useRef(0)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const cur = useRef<{ id: number | null; draft: string[]; dirty: boolean }>({ id: null, draft: [], dirty: false })
  cur.current = { id, draft, dirty }

  const display = useCallback((p: string[]) => (s.tagDisplay ? p.map(toDisplay) : p), [s.tagDisplay])
  const stored = useCallback((p: string[]) => (s.tagDisplay ? p.map(fromDisplay) : p), [s.tagDisplay])

  // the shared detail of the selected segment has arrived: start a fresh draft from it.  Done while rendering
  // (not in an effect) so the editors never show one frame with the previous segment's text.
  if (detail && loaded !== detail.row.id) {
    setLoaded(detail.row.id)
    setDraft(display(detail.row.target))
    setComment(detail.row.comment)
    setDirty(false)
    setTok((t) => t + 1)
  }

  /** re-read the segment from the database and replace the draft (reset, external changes) */
  const reloadFromDb = useCallback(async (sid: number) => {
    const fresh = await api.segment(sid, useSettings.getState().s.qa)
    setDraft(display(fresh.row.target))
    setComment(fresh.row.comment)
    setDirty(false)
    setTok((t) => t + 1)
    useDetail.getState().patchRow(fresh.row)
    tableApi.patch?.(fresh.row)
  }, [display])

  const flush = useCallback(async (): Promise<boolean> => {
    clearTimeout(timer.current)
    const c = cur.current
    if (c.id == null || !c.dirty) return true
    const row = await app.commit(c.id, { target: stored(c.draft) })
    if (!row) return false
    tableApi.patch?.(row)
    setDirty(false)
    app.refreshStats()
    return true
  }, [stored]) // eslint-disable-line react-hooks/exhaustive-deps

  editorApi.flush = flush
  useEffect(() => () => { clearTimeout(timer.current); editorApi.flush = async () => true }, [])
  useEffect(() => {
    if (id != null) return
    setDirty(false)
  }, [id])

  const schedule = () => {
    app.setSaveState('unsaved')
    clearTimeout(timer.current)
    if (useSettings.getState().s.autosave) timer.current = setTimeout(() => { void flush() }, useSettings.getState().s.autosaveMs)
  }

  const row = detail?.row
  const readOnly = !!row?.locked

  const onChange = (i: number, v: string) => {
    const d = draft.slice()
    d[i] = v
    setDraft(d)
    setDirty(true)
    cur.current = { ...cur.current, draft: d, dirty: true }
    schedule()
  }

  const setStatus = async (st: number) => {
    if (id == null) return
    await flush()
    const r = await app.commit(id, { status: st }, 'Статус змінено')
    if (r) { tableApi.patch?.(r); setDetail((d) => (d ? { ...d, row: r } : d)); app.refreshStats() }
  }

  const goNext = () => {
    const ids = tableApi.loadedIds?.() ?? []
    const i = ids.indexOf(id ?? -1)
    if (i >= 0 && ids[i + 1] != null) app.select(ids[i + 1])
  }

  const confirm = async () => {
    if (id == null || !row) return
    await flush()
    const r = await app.commit(id, { status: STATUS.CONFIRMED }, 'Підтверджено')
    if (r) { tableApi.patch?.(r); app.refreshStats(); goNext() }
  }

  const copySource = async () => {
    if (!row || readOnly) return
    const d = display(row.source)
    setDraft(d)
    setTok((t) => t + 1)
    setDirty(true)
    cur.current = { ...cur.current, draft: d, dirty: true }
    await flush()
  }

  useEffect(() => {
    const offs = [
      bus.on('focus-editor', () => areas.current[0]?.focus()),
      bus.on('insert', (t) => {
        if (readOnly || t == null) return
        const h = areas.current[lastFocus.current] ?? areas.current[0]
        h?.insert(t) // the editor reports the change through onChange
      }),
      bus.on('confirm', confirm),
      bus.on('copy-source', copySource),
      bus.on('flush', () => { void flush() }),
      bus.on('refresh', () => { if (cur.current.id != null) void reloadFromDb(cur.current.id) }),
      bus.on('toggle-lock', async () => { if (row && id != null) { const r = await app.commit(id, { locked: !row.locked }); if (r) { tableApi.patch?.(r); setDetail((d) => (d ? { ...d, row: r } : d)) } } }),
      bus.on('toggle-pin', async () => { if (row && id != null) { const r = await app.commit(id, { pinned: !row.pinned }); if (r) { tableApi.patch?.(r); setDetail((d) => (d ? { ...d, row: r } : d)) } } }),
    ]
    return () => offs.forEach((o) => o())
  })

  if (id == null || !row) {
    return <div className="h-full border-t border-border bg-surface"><Empty title="Виберіть сегмент у таблиці">Двічі клацніть рядок або натисніть Enter, щоб почати редагування.</Empty></div>
  }

  const tagsSrc = row.source.flatMap(tagsOf)
  const tagsDst = stored(draft).flatMap(tagsOf)
  const dstCount = new Map<string, number>()
  tagsDst.forEach((t) => dstCount.set(t, (dstCount.get(t) ?? 0) + 1))
  const used = new Map<string, number>()
  const chips = tagsSrc.map((t) => {
    const n = (used.get(t) ?? 0) + 1
    used.set(t, n)
    return { t, ok: (dstCount.get(t) ?? 0) >= n }
  })
  const srcSet = new Map<string, number>()
  tagsSrc.forEach((t) => srcSet.set(t, (srcSet.get(t) ?? 0) + 1))
  const extra = [...dstCount.entries()].filter(([t, n]) => n > (srcSet.get(t) ?? 0)).map(([t]) => t)

  const enLen = row.source.reduce((n, p) => n + visibleLength(p), 0)
  const uaLen = stored(draft).reduce((n, p) => n + visibleLength(p), 0)
  const maxLine = Math.max(0, ...stored(draft).flatMap((p) => p.split('\n').map((l) => visibleLength(l))))
  const limit = s.qa.maxCharsPerLine
  const speaker = (() => { const suf = row.key.split('_').pop() ?? ''; return s.speakerSuffixes[suf] })()
  const mine = (detail?.qa ?? []).slice(0, 3)

  const tabBtn = (t: Tab, label: string) => (
    <button key={t} onClick={() => setTab(t)} className={clsx('relative px-4 py-2.5 text-[13px] transition-colors', tab === t ? 'text-fg' : 'text-fg2 hover:text-fg')}>
      {label}
      {tab === t && <span className="absolute inset-x-2 bottom-0 h-[2px] rounded bg-accent" />}
    </button>
  )

  return (
    <div className="flex h-full min-h-0 flex-col border-t border-border bg-surface">
      <div className="flex items-center border-b border-border pl-2">
        {tabBtn('edit', 'Редактор сегмента')}
        {tabBtn('neighbours', 'Сусідні рядки (±3)')}
        {tabBtn('comments', `Коментарі${row.comment ? ' (1)' : ''}`)}
        <div className="flex-1" />
        <span className="pr-3 font-mono text-[12px] text-muted">ID: {row.id} · {row.key}{row.repeat > 1 ? ` · ще ${row.repeat - 1} ід.` : ''}</span>
      </div>

      {tab === 'edit' && (
        <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
          <div className="grid min-h-0 flex-1 auto-rows-min grid-cols-2 gap-3 overflow-auto pr-1">
            {row.source.map((src, i) => {
              const multi = row.source.length > 1
              const lh = Math.round(s.editorFontSize * 1.5)
              const lines = Math.max((src.match(/\n/g) ?? []).length, ((draft[i] ?? '').match(/\n/g) ?? []).length) + 1
              const h = multi ? Math.min(220, Math.max(76, lines * lh + 22)) : undefined
              const box = clsx('ss-monaco min-h-[64px] border', !multi && 'flex-1')
              return (
                <div key={i} className="contents">
                  <div className={clsx('flex flex-col', !multi && 'h-full')}>
                    <div className="mb-1 flex items-center justify-between text-[12px] text-fg2"><span>Оригінал (EN){multi ? ` · частина ${i + 1}/${row.source.length}` : ''}</span></div>
                    <MonacoText
                      className={clsx(box, 'border-border opacity-90')}
                      style={h != null ? { height: h } : undefined}
                      modelKey={`${row.id}:${i}:s`}
                      value={toDisplay(src)}
                      syncTok={0}
                      readOnly
                      fontSize={s.editorFontSize}
                      mono={s.editorFontFamily === 'mono'}
                      showWhitespace={s.showWhitespace}
                      label={`Оригінал, частина ${i + 1}`}
                    />
                  </div>
                  <div className={clsx('flex flex-col', !multi && 'h-full')}>
                    <div className="mb-1 flex items-center justify-between text-[12px] text-fg2">
                      <span>Переклад (UA){multi ? ` · частина ${i + 1}/${row.source.length}` : ''}</span>
                      {i === 0 && (
                        <span className="flex items-center gap-0.5">
                          <IconButton label={`Копіювати оригінал (${s.hotkeys.copySource})`} onClick={copySource} disabled={readOnly}><Copy size={14} /></IconButton>
                          <IconButton label="Повернути в стан «не перекладено»" onClick={async () => { await app.commit(id, { target: row.source, status: STATUS.UNTRANSLATED }); await reloadFromDb(id) }} disabled={readOnly}><RotateCcw size={14} /></IconButton>
                          <IconButton label={row.locked ? 'Розблокувати' : 'Заблокувати'} onClick={() => bus.emit('toggle-lock')} active={row.locked}>{row.locked ? <Lock size={14} /> : <Unlock size={14} />}</IconButton>
                          <IconButton label={row.pinned ? 'Відкріпити' : 'Закріпити'} onClick={() => bus.emit('toggle-pin')} active={row.pinned}><Pin size={14} /></IconButton>
                        </span>
                      )}
                    </div>
                    <MonacoText
                      className={clsx(box, readOnly ? 'border-border opacity-70' : 'border-accent/70 focus-within:glow-accent')}
                      style={h != null ? { height: h } : undefined}
                      modelKey={`${row.id}:${i}:t`}
                      value={draft[i] ?? ''}
                      syncTok={tok}
                      readOnly={readOnly}
                      onChange={(v) => onChange(i, v)}
                      onFocus={() => { lastFocus.current = i }}
                      onBlur={() => { void flush() }}
                      handleRef={(h) => { areas.current[i] = h }}
                      fontSize={s.editorFontSize}
                      mono={s.editorFontFamily === 'mono'}
                      showWhitespace={s.showWhitespace}
                      limit={limit}
                      label={`Переклад, частина ${i + 1}`}
                      placeholder="Введіть переклад…"
                    />
                  </div>
                </div>
              )
            })}
          </div>
          <div className="flex flex-wrap items-center gap-x-5 gap-y-1.5 text-[12px] text-fg2">
            <span className="flex flex-wrap items-center gap-1.5">Теги:
              {chips.length === 0 && extra.length === 0 && <span className="text-muted">немає</span>}
              {chips.map((c, i) => <button key={i} className={clsx('tag-chip', c.ok ? 'ok' : 'missing')} title={c.ok ? 'Є в перекладі' : 'Відсутній у перекладі — клацніть, щоб вставити'} onClick={() => !c.ok && bus.emit('insert', c.t.startsWith('\\u') ? (s.tagDisplay ? `⟦${c.t.slice(2)}⟧` : String.fromCharCode(parseInt(c.t.slice(2), 16))) : c.t)}>{c.t}</button>)}
              {extra.map((t, i) => <span key={'x' + i} className="tag-chip" style={{ borderColor: '#f4b544', color: '#f4b544' }} title="Зайвий тег">+{t}</span>)}
            </span>
            <span>Довжина: EN <b className="text-fg">{enLen}</b> · UA <b className="text-fg">{uaLen}</b>{limit > 0 && <> · рядок {maxLine}/{limit} <b className={maxLine > limit ? 'text-err' : 'text-ok'}>{maxLine > limit ? '✕' : '✓'}</b></>}</span>
            {speaker && <span>Говорить (за суфіксом ID): <b className="text-fg">{speaker}</b></span>}
            {mine.length > 0 && <span className="flex items-center gap-1 text-warn"><AlertTriangle size={13} />{mine[0].message}{mine.length > 1 ? ` (+${mine.length - 1})` : ''}</span>}
            <span className="flex-1" />
            <span className="flex items-center gap-2">Статус:
              <select className={selectCls + ' h-8'} value={row.status} onChange={(e) => setStatus(Number(e.target.value))} aria-label="Статус сегмента">
                {STATUSES.map((st) => <option key={st.id} value={st.id}>{st.label}</option>)}
              </select>
            </span>
            <Button size="sm" variant="primary" onClick={confirm} disabled={readOnly}><Check size={14} /> Підтвердити <span className="kbd ml-1 !border-black/30 !text-black/70">{s.hotkeys.confirm}</span></Button>
            <span className="text-muted">{dirty ? 'є незбережені зміни' : 'збережено'}</span>
          </div>
        </div>
      )}

      {tab === 'neighbours' && (
        <div className="min-h-0 flex-1 overflow-auto p-2">
          {(detail?.neighbours ?? []).map((n) => (
            <button key={n.id} onClick={() => app.select(n.id)} className={clsx('mb-1 grid w-full grid-cols-[80px_1fr_1fr] gap-3 rounded-md border px-3 py-2 text-left text-[13px]', n.id === id ? 'border-accent/60 bg-accent/10' : 'border-border hover:bg-elevated')}>
              <span className="flex items-center gap-2 font-mono text-[12px] text-fg2"><StatusDot status={n.status} size={13} />{n.id}</span>
              <span className="selectable text-fg2">{preview(n.source)}</span>
              <span className="selectable">{n.status === 0 ? <span className="text-muted">—</span> : preview(n.target)}</span>
            </button>
          ))}
        </div>
      )}

      {tab === 'comments' && (
        <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
          <span className="text-[12px] text-fg2">Коментар до сегмента (бачить перекладач і редактор)</span>
          <MonacoText
            className="ss-monaco min-h-[80px] flex-1 border border-border focus-within:border-accent"
            modelKey={`${row.id}:c`}
            value={comment}
            syncTok={tok}
            onChange={setComment}
            onBlur={async () => { if (comment !== row.comment && id != null) { const r = await app.commit(id, { comment }, 'Коментар'); if (r) { tableApi.patch?.(r); setDetail((d) => (d ? { ...d, row: r } : d)) } } }}
            fontSize={13}
            mono={false}
            showWhitespace={false}
            label="Коментар до сегмента"
            placeholder="Напишіть примітку…"
          />
          <span className="text-[11.5px] text-muted">Коментар зберігається, коли поле втрачає фокус.</span>
        </div>
      )}
    </div>
  )
}
