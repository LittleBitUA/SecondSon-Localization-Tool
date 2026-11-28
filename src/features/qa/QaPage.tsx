import { useMemo, useState } from 'react'
import { ArrowRight } from 'lucide-react'
import { api } from '../../lib/api'
import { LEVELS } from '../../lib/status'
import type { QaLevel } from '../../lib/types'
import { useApp } from '../../store/app'
import { useSettings } from '../../store/settings'
import { Badge, Button, Empty, IconButton, Switch, inputCls } from '../../components/ui'

export function QaPage() {
  const app = useApp()
  const { s, set } = useSettings()
  const [lvl, setLvl] = useState<QaLevel | 'all'>('all')
  const [code, setCode] = useState('')
  const list = useMemo(() => app.qa.filter((q) => (lvl === 'all' || q.level === lvl) && (!code || q.code === code)), [app.qa, lvl, code])
  const codes = useMemo(() => [...new Set(app.qa.map((q) => q.code))].sort(), [app.qa])
  const n = (l: string) => app.qa.filter((q) => q.level === l).length
  const q = s.qa
  const setQa = (p: Partial<typeof q>) => set({ qa: { ...q, ...p } })
  return (
    <div className="flex h-full flex-col p-6"><div className="mx-auto flex min-h-0 w-full max-w-6xl flex-1 flex-col gap-3">
      <div className="flex items-center gap-3"><h1 className="mr-4 whitespace-nowrap text-[20px] font-bold">Контроль якості</h1>
        {(['critical', 'error', 'warning', 'hint'] as QaLevel[]).map((l) => <button key={l} onClick={() => setLvl(lvl === l ? 'all' : l)} className={`rounded-md border px-3 py-1.5 text-[12.5px] ${lvl === l ? 'border-accent bg-accent/15' : 'border-border bg-surface hover:bg-elevated'}`}><span style={{ color: LEVELS[l].color }}>●</span> {LEVELS[l].label}: <b>{n(l)}</b></button>)}
        <div className="flex-1" />
        <select className="h-9 rounded-md border border-border bg-elevated px-2 text-[13px]" value={code} onChange={(e) => setCode(e.target.value)} aria-label="Правило"><option value="">Усі правила</option>{codes.map((c) => <option key={c}>{c}</option>)}</select>
        <Button variant="primary" loading={app.qaRunning} onClick={app.runQa}>Запустити перевірку</Button></div>
      <details className="rounded-xl border border-border bg-surface p-3 text-[13px]"><summary className="cursor-pointer text-fg2">Налаштування перевірок</summary>
        <div className="mt-3 space-y-4">
          <div className="grid grid-cols-3 gap-4">
            <label className="text-[12px] text-fg2">Ліміт символів у рядку (0 = вимкнено)<input type="number" min={0} className={inputCls + ' mt-1'} value={q.maxCharsPerLine} onChange={(e) => setQa({ maxCharsPerLine: Math.max(0, Number(e.target.value) || 0) })} /></label>
            <label className="text-[12px] text-fg2">Підозріло довгий (відношення UA/EN)<input type="number" step={0.1} min={1} className={inputCls + ' mt-1'} value={q.ratioHigh} onChange={(e) => setQa({ ratioHigh: Number(e.target.value) || 2.4 })} /></label>
            <label className="text-[12px] text-fg2">Підозріло короткий<input type="number" step={0.05} min={0.05} max={1} className={inputCls + ' mt-1'} value={q.ratioLow} onChange={(e) => setQa({ ratioLow: Number(e.target.value) || 0.35 })} /></label>
          </div>
          <div className="flex flex-wrap items-center gap-x-8 gap-y-3">
            <label className="flex items-center gap-3 text-[13px]">Словник:
              <select className="h-9 rounded-md border border-border bg-elevated px-2 text-[13px]" value={q.glossaryLevel} onChange={(e) => setQa({ glossaryLevel: e.target.value as typeof q.glossaryLevel })} aria-label="Як використовувати словник">
                <option value="off">не перевіряти</option><option value="hint">лише рекомендації (типово)</option><option value="warning">показувати як попередження</option>
              </select></label>
            <div className="flex items-center gap-3 text-[13px]"><Switch checked={q.checkPunctuation} onChange={(v) => setQa({ checkPunctuation: v })} label="Пунктуація" />Пробіл перед розділовим знаком, непарні лапки й дужки</div>
            <div className="flex items-center gap-3 text-[13px]"><Switch checked={q.styleHints} onChange={(v) => setQa({ styleHints: v })} label="Стилістичні підказки" />Стилістичні підказки (апостроф, три крапки, прямі лапки)</div>
          </div>
          <div>
            <div className="mb-1 text-[12px] text-fg2">Мої правила (програма сама нічого не вигадує: якщо правил немає — вони не перевіряються)</div>
            {q.userRules.map((r, i) => (
              <div key={i} className="mb-1.5 grid grid-cols-[1fr_1fr_1.4fr_32px] gap-2">
                <input className={inputCls + ' h-8'} placeholder="що знайти у перекладі" value={r.bad} onChange={(e) => setQa({ userRules: q.userRules.map((x, k) => (k === i ? { ...x, bad: e.target.value } : x)) })} />
                <input className={inputCls + ' h-8'} placeholder="чим замінити (необов'язково)" value={r.good} onChange={(e) => setQa({ userRules: q.userRules.map((x, k) => (k === i ? { ...x, good: e.target.value } : x)) })} />
                <input className={inputCls + ' h-8'} placeholder="пояснення (необов'язково)" value={r.note} onChange={(e) => setQa({ userRules: q.userRules.map((x, k) => (k === i ? { ...x, note: e.target.value } : x)) })} />
                <button className="text-muted hover:text-err" aria-label="Видалити правило" onClick={() => setQa({ userRules: q.userRules.filter((_, k) => k !== i) })}>×</button>
              </div>))}
            <Button size="sm" onClick={() => setQa({ userRules: [...q.userRules, { bad: '', good: '', note: '' }] })}>Додати правило</Button>
          </div>
        </div>
        <p className="mt-3 text-[12px] text-muted">Завжди перевіряється лише об'єктивне: порожній переклад, кількість частин, службові коди й змінні, переноси рядків, символи без гліфів, суміш кирилиці з латиницею. Словник дає рекомендації, а не вимоги: напис (кнопка, назва) підказується лише тоді, коли весь рядок — саме цей напис. Нічого не виправляється автоматично.</p></details>
      <div className="min-h-0 flex-1 overflow-auto rounded-xl border border-border bg-surface">
        {app.qaStale && !app.qa.length ? <Empty title="Перевірку ще не запущено">Перевіряються сегменти зі статусом, відмінним від «не перекладено».</Empty> : list.length === 0 ? <Empty title="Зауважень немає" /> : (
          <table className="w-full text-[12.5px]"><thead className="sticky top-0 bg-surface text-left text-muted"><tr><th className="w-28 px-3 py-2">Рівень</th><th className="w-20">ID</th><th>Опис і пропозиція</th><th className="w-44">Правило</th><th className="w-28" /></tr></thead>
            <tbody>{list.slice(0, 3000).map((x, i) => (
              <tr key={i} className="border-t border-border/60 hover:bg-elevated/60"><td className="px-3 py-1.5"><Badge color={LEVELS[x.level].color}>{LEVELS[x.level].label}</Badge></td><td className="font-mono text-fg2">{x.segmentId}</td>
                <td className="selectable py-1.5 pr-3">{x.message}{x.suggestion && <div className="text-info">→ {x.suggestion}</div>}</td><td className="font-mono text-muted">{x.code}</td>
                <td className="text-right"><IconButton label="Перейти до сегмента" onClick={() => app.gotoSegment(x.segmentId)}><ArrowRight size={15} /></IconButton><button className="px-2 text-[11.5px] text-muted hover:text-fg" onClick={async () => { await api.qaIgnore(x.segmentId, x.code, true); app.runQa() }}>Хибне</button></td></tr>))}</tbody></table>)}
      </div>
    </div></div>
  )
}
