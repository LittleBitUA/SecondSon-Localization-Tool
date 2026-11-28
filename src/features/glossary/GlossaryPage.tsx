import { AlertTriangle, Download, Plus, Search, Trash2, Upload } from 'lucide-react'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { api, pickFile, pickSave } from '../../lib/api'
import type { GlossaryEntry } from '../../lib/types'
import { useApp } from '../../store/app'
import { Badge, Button, Empty, Field, Modal, Switch, inputCls, selectCls } from '../../components/ui'

export const GLOSSARY_CATEGORIES = ['Персонажі', 'Локації', 'Організації', 'Здібності', 'Предмети', 'Інтерфейс', 'Назви та написи', 'Ігрова механіка', 'Інше']
const blank = (): GlossaryEntry => ({ id: 0, en: '', ua: '', category: 'Інше', context: '', comment: '', approved: true, source: '', variants: '' })

export function GlossaryPage() {
  const app = useApp()
  const [rows, setRows] = useState<GlossaryEntry[]>([])
  const [q, setQ] = useState('')
  const [cat, setCat] = useState('')
  const [edit, setEdit] = useState<GlossaryEntry | null>(null)
  const [dups, setDups] = useState<Set<number>>(new Set())
  const [confl, setConfl] = useState<Set<number>>(new Set())
  const reload = useCallback(async () => {
    const [r, p] = await Promise.all([api.glossary(q, cat), api.glossaryProblems()])
    setRows(r); setDups(new Set(p.duplicates.flat())); setConfl(new Set(p.conflicts.flat()))
  }, [q, cat])
  useEffect(() => { reload().catch((e) => app.toast('err', e.message)) }, [reload]) // eslint-disable-line react-hooks/exhaustive-deps
  const save = async () => { if (!edit) return; try { await api.glossaryUpsert(edit); setEdit(null); await reload(); app.bump(); app.toast('ok', 'Термін збережено') } catch (e) { app.toast('err', (e as Error).message) } }
  const imp = async () => {
    const p = await pickFile([{ name: 'Словник (CSV, TSV, XLSX, HTML, ZIP)', extensions: ['csv', 'tsv', 'xlsx', 'zip', 'html'] }], 'Імпорт глосарія'); if (!p) return
    try { const [a, s] = await api.glossaryImport(p); app.toast('ok', `Імпорт: додано ${a}, пропущено дублікатів ${s}`); app.journal('ok', `Глосарій: імпорт ${p}`); await reload() } catch (e) { app.toast('err', (e as Error).message) }
  }
  const exp = async (ext: string) => {
    const p = await pickSave(`glossary.${ext}`, [{ name: ext.toUpperCase(), extensions: [ext] }]); if (!p) return
    try { const n = await api.glossaryExport(p); app.toast('ok', `Експортовано ${n} термінів`) } catch (e) { app.toast('err', (e as Error).message) }
  }
  const problems = useMemo(() => dups.size + confl.size, [dups, confl])
  return (
    <div className="flex h-full flex-col p-6"><div className="mx-auto flex min-h-0 w-full max-w-6xl flex-1 flex-col gap-3">
      <div className="flex items-center gap-2"><h1 className="mr-4 whitespace-nowrap text-[20px] font-bold">Глосарій</h1>
        <div className="relative flex-1"><Search size={14} className="absolute left-2.5 top-3 text-muted" /><input className={inputCls + ' pl-8'} placeholder="Пошук за всіма полями…" value={q} onChange={(e) => setQ(e.target.value)} /></div>
        <select className={selectCls} value={cat} onChange={(e) => setCat(e.target.value)} aria-label="Категорія"><option value="">Усі категорії</option>{GLOSSARY_CATEGORIES.map((c) => <option key={c}>{c}</option>)}</select>
        <Button onClick={imp}><Upload size={15} /> Імпорт</Button>
        <Button onClick={() => exp('xlsx')}><Download size={15} /> XLSX</Button><Button onClick={() => exp('csv')}>CSV</Button><Button onClick={() => exp('tsv')}>TSV</Button>
        <Button variant="primary" onClick={() => setEdit(blank())}><Plus size={15} /> Термін</Button></div>
      {problems > 0 && <div className="flex items-center gap-2 rounded-md border border-warn/40 bg-warn/10 px-3 py-2 text-[12.5px] text-warn"><AlertTriangle size={15} /> Знайдено {dups.size} дублікатів і {confl.size} суперечливих відповідників (позначені в таблиці).</div>}
      <div className="min-h-0 flex-1 overflow-auto rounded-xl border border-border bg-surface">
        {rows.length === 0 ? <Empty title="Глосарій порожній">Додайте терміни вручну або імпортуйте словник: CSV / TSV / XLSX (колонки: en, ua, category, context, comment, approved, source, variants) чи експорт Google Sheets (HTML або ZIP, наприклад «Second Son.zip»). Терміни зі статусом «потрібна перевірка» імпортуються як пропозиції (не затверджені) і QA їх не використовує. Напис (категорії «Інтерфейс» і «Назви та написи») підказується лише тоді, коли весь рядок — саме цей напис.</Empty> : (
          <table className="w-full text-[13px]"><thead className="sticky top-0 bg-surface text-left text-[12px] text-muted"><tr><th className="px-3 py-2">EN</th><th>UA</th><th>Категорія</th><th>Контекст / коментар</th><th className="w-24">Статус</th><th className="w-24" /></tr></thead>
            <tbody>{rows.map((g) => (
              <tr key={g.id} className="cursor-default border-t border-border/60 hover:bg-elevated/60" onDoubleClick={() => setEdit(g)}>
                <td className="px-3 py-2 font-medium">{g.en}{confl.has(g.id) && <Badge color="#f06a6a" className="ml-2">суперечність</Badge>}{dups.has(g.id) && <Badge color="#f4b544" className="ml-2">дублікат</Badge>}</td>
                <td className="text-accent">{g.ua}{g.variants && <span className="ml-2 text-[11.5px] text-muted">({g.variants})</span>}</td>
                <td className="text-fg2">{g.category}</td><td className="max-w-[320px] truncate text-muted">{[g.context, g.comment].filter(Boolean).join(' · ')}</td>
                <td>{g.approved ? <Badge color="#42c98a">затверджено</Badge> : <Badge>проєкт</Badge>}</td>
                <td className="text-right"><button className="px-2 text-fg2 hover:text-accent" onClick={() => setEdit(g)}>Змінити</button><button className="px-2 text-muted hover:text-err" aria-label="Видалити" onClick={async () => { await api.glossaryDelete(g.id); reload(); app.bump() }}><Trash2 size={14} /></button></td>
              </tr>))}</tbody></table>)}
      </div>
      <p className="text-[12px] text-muted">Перевірка термінів ураховує відмінки: «Делсін» збігається з «Делсіна», «Делсіну». Імена й назви ніколи не замінюються автоматично. Незатверджені терміни не підсвічуються та не перевіряються.</p>
      <Modal open={!!edit} onOpenChange={(o) => !o && setEdit(null)} title={edit?.id ? 'Редагувати термін' : 'Новий термін'} footer={<><Button variant="ghost" onClick={() => setEdit(null)}>Скасувати</Button><Button variant="primary" onClick={save} disabled={!edit?.en.trim() || !edit?.ua.trim()}>Зберегти</Button></>}>
        {edit && <div className="space-y-3">
          <div className="grid grid-cols-2 gap-3"><Field label="Англійський термін"><input className={inputCls} value={edit.en} onChange={(e) => setEdit({ ...edit, en: e.target.value })} /></Field><Field label="Український відповідник"><input className={inputCls} value={edit.ua} onChange={(e) => setEdit({ ...edit, ua: e.target.value })} /></Field></div>
          <Field label="Категорія"><select className={selectCls + ' w-full'} value={edit.category} onChange={(e) => setEdit({ ...edit, category: e.target.value })}>{GLOSSARY_CATEGORIES.map((c) => <option key={c}>{c}</option>)}</select></Field>
          <Field label="Варіанти написання / допустимі форми (через «;»)"><input className={inputCls} value={edit.variants} onChange={(e) => setEdit({ ...edit, variants: e.target.value })} /></Field>
          <Field label="Контекст"><input className={inputCls} value={edit.context} onChange={(e) => setEdit({ ...edit, context: e.target.value })} /></Field>
          <Field label="Коментар"><input className={inputCls} value={edit.comment} onChange={(e) => setEdit({ ...edit, comment: e.target.value })} /></Field>
          <Field label="Джерело"><input className={inputCls} value={edit.source} onChange={(e) => setEdit({ ...edit, source: e.target.value })} /></Field>
          <div className="flex items-center gap-3 text-[13px]"><Switch checked={edit.approved} onChange={(v) => setEdit({ ...edit, approved: v })} label="Затверджено" /> Затверджений термін (використовується в підказках та QA)</div>
        </div>}
      </Modal>
    </div></div>
  )
}
