import clsx from 'clsx'
import { BookOpen, Database, History, Info, ShieldCheck, ImagePlus, X } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { convertFileSrc } from '@tauri-apps/api/core'
import { api, pickFile } from '../../lib/api'
import { LEVELS } from '../../lib/status'
import { preview, toDisplay } from '../../lib/text'
import type { GlossaryEntry, HistoryRow, QaIssue, SegDetail, TmMatch } from '../../lib/types'
import { useApp } from '../../store/app'
import type { RightTab } from '../../store/settings'
import { useSettings } from '../../store/settings'
import { Badge, Button, Empty, inputCls } from '../../components/ui'
import { bus } from './bus'
import { tableApi } from './SegmentTable'
import { useDetail } from './detailStore'

const TABS: { id: RightTab; label: string; icon: typeof Info }[] = [
  { id: 'context', label: 'Контекст', icon: Info },
  { id: 'glossary', label: 'Глосарій', icon: BookOpen },
  { id: 'tm', label: 'ТМ', icon: Database },
  { id: 'qa', label: 'QA', icon: ShieldCheck },
  { id: 'history', label: 'Історія', icon: History },
]

interface Ctx { speaker?: string; addressee?: string; scene?: string; chapter?: string; location?: string; kind?: string; emotion?: string; situation?: string; screenshot?: string; reference?: string }
const FIELDS: { k: keyof Ctx; label: string }[] = [
  { k: 'speaker', label: 'Персонаж' }, { k: 'addressee', label: 'Кому адресовано' }, { k: 'scene', label: 'Сцена' }, { k: 'chapter', label: 'Розділ' },
  { k: 'location', label: 'Локація' }, { k: 'kind', label: 'Тип тексту' }, { k: 'emotion', label: 'Емоція' }, { k: 'situation', label: 'Ситуація' },
]

export function RightPanel() {
  const { s, set } = useSettings()
  const id = useApp((x) => x.selectedId)
  const lastSaved = useApp((x) => x.lastSaved)
  const shared = useDetail((x) => x.detail)
  const detail: SegDetail | null = shared && shared.row.id === id ? shared : null
  const [hist, setHist] = useState<HistoryRow[]>([])

  useEffect(() => {
    if (s.rightTab !== 'history' || id == null) return
    api.history(id, 100).then(setHist).catch(() => {})
  }, [s.rightTab, id, lastSaved])

  return (
    <aside className="flex h-full min-h-0 flex-col border-l border-border bg-surface">
      <div className="flex border-b border-border">
        {TABS.map((t) => {
          const Icon = t.icon
          const active = s.rightTab === t.id
          const count = t.id === 'glossary' ? detail?.glossary.length : t.id === 'tm' ? detail?.tm.length : t.id === 'qa' ? detail?.qa.length : undefined
          return (
            <button key={t.id} onClick={() => set({ rightTab: t.id })} className={clsx('relative flex flex-1 flex-col items-center gap-1 px-1 py-2 text-[12px] transition-colors', active ? 'text-accent' : 'text-fg2 hover:text-fg')} aria-pressed={active}>
              <Icon size={18} />
              <span>{t.label}{count ? ` ${count}` : ''}</span>
              {active && <span className="absolute inset-x-2 bottom-0 h-[2px] rounded bg-accent" />}
            </button>
          )
        })}
      </div>
      <div className="min-h-0 flex-1 overflow-auto">
        {!detail ? <Empty title="Сегмент не вибрано" icon={<Info size={26} />}>Оберіть рядок у таблиці, щоб побачити контекст, терміни, збіги з пам'яті та перевірки.</Empty> : (
          <>
            {s.rightTab === 'context' && <ContextTab d={detail} />}
            {s.rightTab === 'glossary' && <GlossaryTab list={detail.glossary} />}
            {s.rightTab === 'tm' && <TmTab list={detail.tm} />}
            {s.rightTab === 'qa' && <QaTab list={detail.qa} />}
            {s.rightTab === 'history' && <HistoryTab rows={hist} />}
          </>
        )}
      </div>
    </aside>
  )
}

function ContextTab({ d }: { d: SegDetail }) {
  const app = useApp()
  const { s } = useSettings()
  const row = d.row
  const ctx: Ctx = useMemo(() => { try { return JSON.parse(row.context || '{}') } catch { return {} } }, [row.context])
  const [local, setLocal] = useState<Ctx>(ctx)
  const [comment, setComment] = useState(row.comment)
  useEffect(() => { setLocal(ctx); setComment(row.comment) }, [row.id, row.context, row.comment]) // eslint-disable-line react-hooks/exhaustive-deps
  const save = async (next: Ctx) => {
    const r = await app.commit(row.id, { context: JSON.stringify(next) })
    if (r) tableApi.patch?.(r)
  }
  const suffix = row.key.split('_').pop() ?? ''
  const prev = d.neighbours.filter((n) => n.ord < row.ord).slice(-2)
  const next = d.neighbours.filter((n) => n.ord > row.ord).slice(0, 2)
  return (
    <div className="space-y-4 p-3">
      <section>
        <h3 className="mb-2 flex items-center gap-2 text-[13px] font-semibold"><Info size={15} className="text-accent" /> Контекст сегмента</h3>
        <dl className="mb-3 grid grid-cols-[110px_1fr] gap-x-3 gap-y-1.5 text-[12.5px]">
          <dt className="text-muted">Тип</dt><dd>{row.category === 'UI' ? 'Інтерфейс' : 'Субтитр'}</dd>
          <dt className="text-muted">Група ID</dt><dd className="font-mono">{row.prefix}</dd>
          <dt className="text-muted">Суфікс ID</dt><dd className="font-mono">{suffix}{s.speakerSuffixes[suffix] ? ` → ${s.speakerSuffixes[suffix]}` : ''}</dd>
          <dt className="text-muted">Однакових ID</dt><dd>{row.repeat}{row.repeat > 1 ? ` (${row.keys.slice(0, 3).join(', ')}${row.keys.length > 3 ? '…' : ''})` : ''}</dd>
        </dl>
        <p className="mb-2 text-[11.5px] text-muted">Поля нижче заповнює редактор; програма не вигадує персонажів, емоції чи сюжет, якщо їх немає у джерелі.</p>
        <div className="space-y-1.5">
          {FIELDS.map((f) => (
            <label key={f.k} className="grid grid-cols-[110px_1fr] items-center gap-2 text-[12.5px] text-fg2">
              {f.label}
              <input className={inputCls + ' h-8'} value={local[f.k] ?? ''} onChange={(e) => setLocal({ ...local, [f.k]: e.target.value })} onBlur={() => { if ((local[f.k] ?? '') !== (ctx[f.k] ?? '')) void save(local) }} />
            </label>
          ))}
        </div>
      </section>
      <section>
        <h3 className="mb-2 text-[13px] font-semibold">Скриншот / довідковий матеріал</h3>
        {local.screenshot ? (
          <div className="relative overflow-hidden rounded-lg border border-border">
            <img src={convertFileSrc(local.screenshot)} alt="Скриншот до сегмента" className="max-h-44 w-full object-cover" />
            <button className="absolute right-1.5 top-1.5 rounded bg-black/70 p-1 hover:bg-black" aria-label="Прибрати скриншот" onClick={() => { const n = { ...local, screenshot: undefined }; setLocal(n); void save(n) }}><X size={14} /></button>
          </div>
        ) : (
          <Button size="sm" onClick={async () => { const p = await pickFile([{ name: 'Зображення', extensions: ['png', 'jpg', 'jpeg', 'webp'] }]); if (p) { const n = { ...local, screenshot: p }; setLocal(n); void save(n) } }}><ImagePlus size={14} /> Додати скриншот…</Button>
        )}
        <input className={inputCls + ' mt-2 h-8'} placeholder="Посилання або шлях до довідки" value={local.reference ?? ''} onChange={(e) => setLocal({ ...local, reference: e.target.value })} onBlur={() => { if ((local.reference ?? '') !== (ctx.reference ?? '')) void save(local) }} />
      </section>
      <section>
        <h3 className="mb-2 text-[13px] font-semibold">Примітка</h3>
        <textarea className="h-20 w-full resize-none rounded-md border border-border bg-bg p-2 text-[13px] outline-none focus:border-accent" value={comment} onChange={(e) => setComment(e.target.value)} onBlur={async () => { if (comment !== row.comment) { const r = await app.commit(row.id, { comment }, 'Коментар'); if (r) tableApi.patch?.(r) } }} placeholder="Коментар перекладача або редактора…" />
      </section>
      <section>
        <h3 className="mb-2 text-[13px] font-semibold">Поруч у файлі</h3>
        {[...prev, ...next].map((n) => (
          <button key={n.id} onClick={() => app.select(n.id)} className="mb-1 block w-full rounded border border-border px-2 py-1.5 text-left text-[12px] hover:bg-elevated">
            <span className="font-mono text-muted">{n.key}</span>
            <span className="selectable block truncate text-fg2">{preview(n.source)}</span>
          </button>
        ))}
      </section>
    </div>
  )
}

function GlossaryTab({ list }: { list: GlossaryEntry[] }) {
  if (!list.length) return <Empty icon={<BookOpen size={26} />} title="Термінів у цьому сегменті немає">Додайте терміни на сторінці «Глосарій» — вони підсвічуватимуться тут.</Empty>
  return (
    <div className="space-y-2 p-3">
      {list.map((g) => (
        <div key={g.id} className="rounded-lg border border-border bg-bg/60 p-2.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[13px]"><b>{g.en}</b> → <b className="text-accent">{g.ua}</b></span>
            <Button size="sm" onClick={() => bus.emit('insert', g.ua)}>Вставити</Button>
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11.5px] text-muted">{g.category && <Badge>{g.category}</Badge>}{g.variants && <span>форми: {g.variants}</span>}{g.comment && <span>{g.comment}</span>}</div>
        </div>
      ))}
    </div>
  )
}

function TmTab({ list }: { list: TmMatch[] }) {
  const app = useApp()
  if (!list.length) return <Empty icon={<Database size={26} />} title="Збігів у пам'яті перекладів немає">Підтверджені переклади потрапляють у пам'ять автоматично.</Empty>
  return (
    <div className="space-y-2 p-3">
      {list.map((m) => (
        <div key={m.id} className="rounded-lg border border-border bg-bg/60 p-2.5">
          <div className="mb-1 flex items-center justify-between"><Badge color={m.score >= 100 ? '#42c98a' : m.score >= 85 ? '#f4b544' : '#5dadff'}>{m.score}%</Badge>
            <Button size="sm" onClick={async () => {
              const id = app.selectedId; if (id == null) return
              const detail = await api.segment(id, useSettings.getState().s.qa)
              if (detail.row.source.length !== 1) { app.toast('warn', 'Багаточастинний субтитр: скопіюйте потрібну частину вручну'); return }
              bus.emit('flush')
              const r = await app.commit(id, { target: [m.tgt] }, 'Застосовано з ТМ'); if (r) { tableApi.patch?.(r); bus.emit('refresh') }
            }}>Застосувати</Button></div>
          <div className="selectable text-[12px] text-fg2">{toDisplay(m.src)}</div>
          <div className="selectable mt-1 text-[13px]">{toDisplay(m.tgt)}</div>
        </div>
      ))}
    </div>
  )
}

export function IssueRow({ q, onIgnore }: { q: QaIssue; onIgnore?: () => void }) {
  const lv = LEVELS[q.level]
  return (
    <div className="rounded-lg border bg-bg/60 p-2.5 text-[12.5px]" style={{ borderColor: `${lv.color}55` }}>
      <div className="flex items-center justify-between gap-2"><Badge color={lv.color}>{lv.label}</Badge>{onIgnore && <button className="text-[11.5px] text-muted hover:text-fg" onClick={onIgnore}>Хибне спрацювання</button>}</div>
      <div className="selectable mt-1">{q.message}</div>
      {q.suggestion && <div className="selectable mt-1 text-info">Пропозиція: {q.suggestion}</div>}
    </div>
  )
}

function QaTab({ list }: { list: QaIssue[] }) {
  const app = useApp()
  if (!list.length) return <Empty icon={<ShieldCheck size={26} />} title="Зауважень немає">Перевірка виконується для перекладених сегментів.</Empty>
  return <div className="space-y-2 p-3">{list.map((q, i) => <IssueRow key={i} q={q} onIgnore={async () => { await api.qaIgnore(q.segmentId, q.code, true); app.toast('info', 'Позначено як хибне спрацювання'); bus.emit('refresh'); app.runQa() }} />)}</div>
}

function HistoryTab({ rows }: { rows: HistoryRow[] }) {
  const app = useApp()
  if (!rows.length) return <Empty icon={<History size={26} />} title="Змін ще не було" />
  return (
    <div className="space-y-2 p-3">
      {rows.map((h) => (
        <div key={h.id} className="rounded-lg border border-border bg-bg/60 p-2.5 text-[12px]">
          <div className="mb-1 flex items-center justify-between text-muted"><span>{new Date(h.ts * 1000).toLocaleString('uk-UA')} · пакет {h.batch}</span>
            <button className="text-fg2 hover:text-accent" onClick={async () => { const r = await app.commit(h.segmentId, { target: h.oldTarget, status: h.oldStatus }, 'Відновлено'); if (r) { tableApi.patch?.(r); app.refreshStats() } }}>Відновити попередню</button></div>
          <div className="selectable text-fg2 line-through decoration-err/50">{preview(h.oldTarget)}</div>
          <div className="selectable mt-0.5">{preview(h.newTarget)}</div>
        </div>
      ))}
    </div>
  )
}

export { clsx as _clsx }
