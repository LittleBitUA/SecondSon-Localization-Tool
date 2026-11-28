import { useEffect, useMemo, useState } from 'react'
import { api } from '../../lib/api'
import { preview } from '../../lib/text'
import type { HistoryRow } from '../../lib/types'
import { useApp } from '../../store/app'
import { Button, Empty } from '../../components/ui'
import { statusDef } from '../../lib/status'

export function HistoryPage() {
  const app = useApp()
  const [rows, setRows] = useState<HistoryRow[]>([])
  const reload = () => api.history(null, 800).then(setRows).catch((e) => app.toast('err', e.message))
  useEffect(() => { reload() }, [app.listVersion, app.lastSaved]) // eslint-disable-line react-hooks/exhaustive-deps
  const batches = useMemo(() => { const m = new Map<number, HistoryRow[]>(); rows.forEach((r) => (m.get(r.batch) ?? m.set(r.batch, []).get(r.batch)!).push(r)); return [...m.entries()] }, [rows])
  return (
    <div className="h-full overflow-auto p-6"><div className="mx-auto max-w-5xl space-y-2">
      <h1 className="text-[20px] font-bold">Історія змін</h1>
      <p className="text-[12.5px] text-fg2">Кожна зміна записується до проєкту. Пакет (імпорт, масова заміна, групова дія) можна скасувати цілком.</p>
      {batches.length === 0 ? <Empty title="Змін ще не було" /> : batches.map(([b, items]) => (
        <div key={b} className="rounded-xl border border-border bg-surface">
          <div className="flex items-center justify-between border-b border-border px-4 py-2 text-[12.5px]"><span>Пакет <b>{b}</b> · {items.length} змін · {new Date(items[0].ts * 1000).toLocaleString('uk-UA')}</span>
            <Button size="sm" onClick={async () => { const n = await api.undoBatch(b); app.bump(); app.refreshStats(); app.toast('ok', `Скасовано змін: ${n}`); reload() }}>Скасувати пакет</Button></div>
          {items.slice(0, 6).map((h) => <div key={h.id} className="grid grid-cols-[70px_1fr_1fr_110px] gap-3 border-b border-border/50 px-4 py-1.5 text-[12.5px] last:border-0"><button className="text-left font-mono text-accent hover:underline" onClick={() => app.gotoSegment(h.segmentId)}>{h.segmentId}</button><span className="selectable truncate text-fg2">{preview(h.oldTarget)}</span><span className="selectable truncate">{preview(h.newTarget)}</span><span className="text-muted">{statusDef(h.oldStatus).short} → {statusDef(h.newStatus).short}</span></div>)}
          {items.length > 6 && <div className="px-4 py-1.5 text-[12px] text-muted">…і ще {items.length - 6}</div>}
        </div>))}
    </div></div>
  )
}
