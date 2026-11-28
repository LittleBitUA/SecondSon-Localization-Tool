import { useState } from 'react'
import { api } from '../../lib/api'
import { preview } from '../../lib/text'
import type { ReplaceItem, SearchOpts } from '../../lib/types'
import { useApp } from '../../store/app'
import { Button, Empty, inputCls } from '../../components/ui'
import { useHits } from '../editor/BottomPanel'

const FIELDS = [['id', 'ID'], ['source', 'Оригінал'], ['target', 'Переклад'], ['comment', 'Коментарі'], ['glossary', 'Глосарій']] as const

export function SearchPage() {
  const app = useApp()
  const hits = useHits()
  const [o, setO] = useState<SearchOpts>({ query: '', fields: ['source', 'target'], regex: false, caseSensitive: false, wholeWord: false, onlyUntranslated: false, onlyUnconfirmed: false, prefix: null })
  const [rep, setRep] = useState('')
  const [pv, setPv] = useState<ReplaceItem[] | null>(null)
  const [batch, setBatch] = useState<number | null>(null)
  const [busy, setBusy] = useState(false)
  const go = async () => {
    setBusy(true)
    try { const h = await api.search({ ...o, limit: 5000 }); hits.set(o.query, h); app.journal('info', `Пошук «${o.query}»: ${h.length} збігів`); setPv(null) } catch (e) { app.toast('err', (e as Error).message) } finally { setBusy(false) }
  }
  const preview_ = async () => { try { setPv(await api.replacePreview(o, rep)) } catch (e) { app.toast('err', (e as Error).message) } }
  const apply = async () => {
    if (!pv?.length) return
    try { const b = await api.replaceApply(pv); setBatch(b); setPv(null); app.bump(); app.refreshStats(); app.journal('ok', `Заміна «${o.query}» → «${rep}»: ${pv.length} сегментів, пакет ${b}`); app.toast('ok', `Замінено в ${pv.length} сегментах. Можна скасувати.`) } catch (e) { app.toast('err', (e as Error).message) }
  }
  const chk = (k: 'regex' | 'caseSensitive' | 'wholeWord' | 'onlyUntranslated' | 'onlyUnconfirmed', l: string) => <label className="flex items-center gap-2 text-[13px]"><input type="checkbox" checked={!!o[k]} onChange={(e) => setO({ ...o, [k]: e.target.checked })} />{l}</label>
  return (
    <div className="h-full overflow-auto p-6"><div className="mx-auto max-w-6xl space-y-3">
      <h1 className="text-[20px] font-bold">Пошук і заміна</h1>
      <div className="space-y-3 rounded-xl border border-border bg-surface p-4">
        <div className="flex gap-2"><input id="global-search" autoFocus className={inputCls} placeholder="Що шукати…" value={o.query} onChange={(e) => setO({ ...o, query: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && go()} /><Button variant="primary" onClick={go} loading={busy}>Знайти</Button></div>
        <div className="flex flex-wrap gap-x-6 gap-y-2">{chk('regex', 'Регулярний вираз')}{chk('caseSensitive', 'Враховувати регістр')}{chk('wholeWord', 'Лише ціле слово')}{chk('onlyUntranslated', 'Лише неперекладені')}{chk('onlyUnconfirmed', 'Лише непідтверджені')}</div>
        <div className="flex flex-wrap items-center gap-4 text-[13px]"><span className="text-fg2">Де шукати:</span>{FIELDS.map(([k, l]) => <label key={k} className="flex items-center gap-1.5"><input type="checkbox" checked={o.fields?.includes(k)} onChange={(e) => setO({ ...o, fields: e.target.checked ? [...(o.fields ?? []), k] : (o.fields ?? []).filter((x) => x !== k) })} />{l}</label>)}
          <label className="flex items-center gap-2"><span className="text-fg2">Група ID:</span><select className="h-8 rounded-md border border-border bg-elevated px-2" value={o.prefix ?? ''} onChange={(e) => setO({ ...o, prefix: e.target.value || null })}><option value="">усі</option>{app.project?.prefixes.map((p) => <option key={p.prefix} value={p.prefix}>{p.prefix}</option>)}</select></label></div>
        <div className="flex gap-2 border-t border-border pt-3"><input className={inputCls} placeholder="Замінити на… (лише в перекладі)" value={rep} onChange={(e) => setRep(e.target.value)} /><Button onClick={preview_} disabled={!o.query}>Попередній перегляд</Button></div>
        <p className="text-[12px] text-muted">Заміна працює лише в перекладі, пропускає неперекладені й заблоковані сегменти, спершу показує зміни, виконується одним пакетом і скасовується.</p>
      </div>
      {batch != null && <div className="flex items-center gap-3 rounded-md border border-ok/40 bg-ok/10 px-3 py-2 text-[13px] text-ok">Заміну виконано (пакет {batch}). <Button size="sm" onClick={async () => { await api.undoBatch(batch); setBatch(null); app.bump(); app.refreshStats(); app.toast('ok', 'Заміну скасовано') }}>Скасувати заміну</Button></div>}
      {pv && (
        <div className="rounded-xl border border-accent/40 bg-surface">
          <div className="flex items-center justify-between border-b border-border px-4 py-2.5"><span className="text-[13px]">Зміниться сегментів: <b className="text-accent">{pv.length}</b></span><Button variant="primary" size="sm" disabled={!pv.length} onClick={apply}>Застосувати</Button></div>
          <div className="max-h-[320px] overflow-auto">{pv.length === 0 ? <Empty title="Нічого не зміниться" /> : pv.slice(0, 500).map((x) => <div key={x.segmentId} className="grid grid-cols-[70px_1fr_1fr] gap-3 border-b border-border/60 px-4 py-1.5 text-[12.5px]"><span className="font-mono text-fg2">{x.segmentId}</span><span className="selectable text-fg2 line-through decoration-err/50">{preview(x.before)}</span><span className="selectable">{preview(x.after)}</span></div>)}</div>
        </div>)}
      <div className="rounded-xl border border-border bg-surface">
        <div className="border-b border-border px-4 py-2.5 text-[13px]">Результати: <b>{hits.hits.length}</b>{hits.hits.length >= 5000 ? ' (показано перші 5000)' : ''}</div>
        <div className="max-h-[420px] overflow-auto">{hits.hits.length === 0 ? <Empty title="Нічого не знайдено або пошук не запускався" /> : hits.hits.slice(0, 1500).map((h, i) => <button key={i} onClick={() => h.segmentId && app.gotoSegment(h.segmentId)} className="grid w-full grid-cols-[70px_90px_1fr] gap-3 border-b border-border/60 px-4 py-1.5 text-left text-[12.5px] hover:bg-elevated/60"><span className="font-mono text-fg2">{h.segmentId || '—'}</span><span className="text-muted">{h.field}</span><span className="selectable truncate">{h.text.replace(/\n/g, ' ⏎ ')}</span></button>)}</div>
      </div>
    </div></div>
  )
}
