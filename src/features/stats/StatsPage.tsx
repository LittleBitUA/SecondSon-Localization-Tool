import { useEffect } from 'react'
import { useApp } from '../../store/app'
import { Progress } from '../../components/ui'

export function StatsPage() {
  const app = useApp()
  const st = app.stats
  useEffect(() => { app.refreshStats(true) }, [app.listVersion]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!st) return <div className="p-6 text-fg2">Завантаження…</div>
  const row = (label: string, n: number, color: string) => <div className="flex items-center gap-3 text-[13px]"><span className="h-2.5 w-2.5 rounded-sm" style={{ background: color }} /><span className="w-44 text-fg2">{label}</span><b>{n}</b></div>
  return (
    <div className="h-full overflow-auto p-6"><div className="mx-auto max-w-5xl space-y-5">
      <h1 className="text-[20px] font-bold">Статистика</h1>
      <div className="grid grid-cols-3 gap-4">
        {[['Перекладено', st.translatedPct, '#5dadff'], ['Відредаговано', st.editedPct, '#a78bfa'], ['Підтверджено', st.confirmedPct, '#42c98a']].map(([l, v, c]) => (
          <div key={l as string} className="rounded-xl border border-border bg-surface p-4"><div className="text-[12px] text-muted">{l}</div><div className="my-1 text-[30px] font-bold">{v}%</div><Progress value={v as number} segments={[{ v: v as number, color: c as string }]} className="h-2" /></div>
        ))}
      </div>
      <div className="grid grid-cols-2 gap-4">
        <div className="space-y-2 rounded-xl border border-border bg-surface p-4">
          <div className="mb-1 text-[13px] font-semibold">За статусами</div>
          {row('Не перекладено', st.untranslated, '#69717d')}{row('Чернетка', st.draft, '#f4b544')}{row('Перекладено', st.translated, '#5dadff')}{row('Потребує редактури', st.needsReview, '#ff6a1a')}{row('Відредаговано', st.edited, '#a78bfa')}{row('Підтверджено', st.confirmed, '#42c98a')}{row('Під питанням', st.query, '#f06a6a')}
        </div>
        <div className="space-y-2 rounded-xl border border-border bg-surface p-4 text-[13px]">
          <div className="mb-1 font-semibold">Обсяг</div>
          <div className="flex justify-between"><span className="text-fg2">Усього сегментів</span><b>{st.total}</b></div>
          <div className="flex justify-between"><span className="text-fg2">У розрахунку прогресу</span><b>{st.counted}</b></div>
          <div className="flex justify-between"><span className="text-fg2">Заблоковано (не враховується)</span><b>{st.locked}</b></div>
          <div className="flex justify-between"><span className="text-fg2">Слова EN / UA</span><b>{st.wordsEn.toLocaleString('uk-UA')} / {st.wordsUa.toLocaleString('uk-UA')}</b></div>
          <div className="flex justify-between"><span className="text-fg2">Символи EN / UA</span><b>{st.charsEn.toLocaleString('uk-UA')} / {st.charsUa.toLocaleString('uk-UA')}</b></div>
          <div className="flex justify-between"><span className="text-fg2">Відкриті QA-проблеми</span><b>{app.qaStale ? '— (запустіть QA)' : app.qa.filter((q) => q.level !== 'hint').length}</b></div>
        </div>
      </div>
      <div className="rounded-xl border border-border bg-surface p-4">
        <div className="mb-3 text-[13px] font-semibold">Прогрес за файлами (групами ID)</div>
        <table className="w-full text-[12.5px]"><thead className="text-left text-muted"><tr><th className="pb-1">Група</th><th className="w-20 text-right">Сегментів</th><th className="w-24 text-right">Перекладено</th><th className="w-24 text-right">Відредаг.</th><th className="w-24 text-right">Підтверджено</th><th className="w-48 pl-4">Прогрес</th></tr></thead>
          <tbody>{st.byPrefix.map((p) => { const pct = p.total ? Math.round((p.translated * 1000) / p.total) / 10 : 0; return (
            <tr key={p.prefix} className="border-t border-border/60"><td className="py-1.5 font-mono">{p.prefix}</td><td className="text-right">{p.total}</td><td className="text-right">{p.translated}</td><td className="text-right">{p.edited}</td><td className="text-right">{p.confirmed}</td><td className="pl-4"><Progress value={pct} /></td></tr>) })}</tbody></table>
      </div>
      <p className="text-[12px] text-muted">Правила: у базу прогресу входять усі незаблоковані сегменти. «Перекладено» = переклад, редагований або підтверджений; «Відредаговано» = редагований або підтверджений; «Підтверджено» — лише підтверджені. Чернетки, сегменти «потребує редактури» та «під питанням» вважаються відкритою роботою.</p>
    </div></div>
  )
}
