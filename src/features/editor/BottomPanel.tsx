import clsx from 'clsx'
import { ArrowRight, X } from 'lucide-react'
import { useMemo } from 'react'
import { api } from '../../lib/api'
import { LEVELS } from '../../lib/status'
import { useApp } from '../../store/app'
import type { BottomTab } from '../../store/settings'
import { useSettings } from '../../store/settings'
import { Badge, Button, Empty, IconButton, Spinner } from '../../components/ui'
import { create } from 'zustand'
import type { Hit } from '../../lib/types'

export const useHits = create<{ hits: Hit[]; query: string; set: (q: string, h: Hit[]) => void }>((set) => ({ hits: [], query: '', set: (query, hits) => set({ query, hits }) }))

export function BottomPanel() {
  const { s, set } = useSettings()
  const app = useApp()
  const hits = useHits()
  const errors = useMemo(() => app.qa.filter((q) => q.level === 'critical' || q.level === 'error'), [app.qa])
  const warnings = useMemo(() => app.qa.filter((q) => q.level === 'warning' || q.level === 'hint'), [app.qa])
  const tabs: { id: BottomTab; label: string; n?: number }[] = [
    { id: 'errors', label: 'Помилки', n: errors.length },
    { id: 'warnings', label: 'Попередження', n: warnings.length },
    { id: 'search', label: 'Результати пошуку', n: hits.hits.length || undefined },
    { id: 'journal', label: 'Журнал операцій', n: app.log.length || undefined },
  ]
  const list = s.bottomTab === 'errors' ? errors : warnings
  return (
    <div className="flex h-full min-h-0 flex-col border-t border-border bg-surface">
      <div className="flex items-center border-b border-border pl-2">
        {tabs.map((t) => (
          <button key={t.id} onClick={() => set({ bottomTab: t.id })} className={clsx('relative px-4 py-2 text-[13px]', s.bottomTab === t.id ? 'text-fg' : 'text-fg2 hover:text-fg')}>
            {t.label}{t.n != null ? ` (${t.n})` : ''}
            {s.bottomTab === t.id && <span className="absolute inset-x-2 bottom-0 h-[2px] rounded bg-accent" />}
          </button>
        ))}
        <div className="flex-1" />
        {(s.bottomTab === 'errors' || s.bottomTab === 'warnings') && <Button size="sm" variant="ghost" onClick={app.runQa} loading={app.qaRunning}>Перевірити</Button>}
        <IconButton label="Сховати панель" onClick={() => set({ bottomOpen: false })}><X size={15} /></IconButton>
      </div>
      <div className="min-h-0 flex-1 overflow-auto">
        {(s.bottomTab === 'errors' || s.bottomTab === 'warnings') && (
          app.qaRunning ? <div className="flex h-full items-center justify-center gap-2 text-fg2"><Spinner /> Перевірка…</div> :
          app.qaStale && !app.qa.length ? <Empty title="Перевірку якості ще не запущено">Натисніть «Перевірити» або F8.</Empty> :
          list.length === 0 ? <Empty title={s.bottomTab === 'errors' ? 'Помилок немає' : 'Попереджень немає'} /> : (
            <table className="w-full text-[12.5px]"><thead className="sticky top-0 bg-surface text-left text-muted"><tr><th className="w-24 px-3 py-1.5">Тип</th><th className="w-20">ID</th><th>Опис</th><th className="w-56">Ключ</th><th className="w-16 text-center">Перейти</th></tr></thead>
              <tbody>{list.slice(0, 2000).map((q, i) => (
                <tr key={i} className="border-t border-border/60 hover:bg-elevated/60">
                  <td className="px-3 py-1.5"><Badge color={LEVELS[q.level].color}>{LEVELS[q.level].label}</Badge></td>
                  <td className="font-mono text-fg2">{q.segmentId}</td>
                  <td className="selectable pr-3">{q.message}</td>
                  <td className="truncate font-mono text-muted">{q.key}</td>
                  <td className="text-center"><IconButton label="Перейти до сегмента" onClick={() => app.gotoSegment(q.segmentId)}><ArrowRight size={15} /></IconButton></td>
                </tr>))}</tbody></table>
          )
        )}
        {s.bottomTab === 'search' && (hits.hits.length === 0 ? <Empty title="Результатів пошуку немає">Скористайтеся сторінкою «Пошук і заміна» (Ctrl+Shift+F).</Empty> : (
          <div>{hits.hits.slice(0, 2000).map((h, i) => (
            <button key={i} onClick={() => h.segmentId && app.gotoSegment(h.segmentId)} className="grid w-full grid-cols-[70px_90px_1fr] gap-3 border-b border-border/60 px-3 py-1.5 text-left text-[12.5px] hover:bg-elevated/60">
              <span className="font-mono text-fg2">{h.segmentId || '—'}</span><span className="text-muted">{h.field}</span><span className="selectable truncate">{h.text.replace(/\n/g, ' ⏎ ')}</span>
            </button>))}</div>))}
        {s.bottomTab === 'journal' && (app.log.length === 0 ? <Empty title="Журнал порожній" /> : (
          <div className="font-mono text-[12px]">{app.log.map((l) => <div key={l.id} className="flex gap-3 border-b border-border/40 px-3 py-1"><span className="text-muted">{new Date(l.ts).toLocaleTimeString('uk-UA')}</span><span className={l.level === 'err' ? 'text-err' : l.level === 'warn' ? 'text-warn' : l.level === 'ok' ? 'text-ok' : 'text-fg2'}>{l.text}</span></div>)}</div>))}
      </div>
    </div>
  )
}
export { api as _api }
