import { ChevronDown, ChevronRight, FileText, Search } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { useApp } from '../../store/app'
import { Progress, inputCls } from '../../components/ui'

/** "Files" of this project are the groups of text ids (first two id tokens): the game stores all text in ONE resource file. */
export function FilesPage() {
  const app = useApp()
  const [q, setQ] = useState('')
  const [open, setOpen] = useState<Record<string, boolean>>({ u: true, m: true })
  useEffect(() => { app.refreshStats(true) }, []) // eslint-disable-line react-hooks/exhaustive-deps
  const by = useMemo(() => new Map((app.stats?.byPrefix ?? []).map((p) => [p.prefix, p])), [app.stats])
  const groups = useMemo(() => {
    const m = new Map<string, { prefix: string; total: number; translated: number }[]>()
    for (const p of app.project?.prefixes ?? []) {
      if (q && !p.prefix.toLowerCase().includes(q.toLowerCase())) continue
      const root = p.prefix.split('_')[0]
      ;(m.get(root) ?? m.set(root, []).get(root)!).push({ ...p, translated: by.get(p.prefix)?.translated ?? p.translated })
    }
    return [...m.entries()]
  }, [app.project, q, by])
  return (
    <div className="h-full overflow-auto p-6"><div className="mx-auto max-w-4xl space-y-3">
      <h1 className="text-[20px] font-bold">Файли</h1>
      <p className="text-[12.5px] text-fg2">Гра зберігає весь текст в одному файлі <span className="font-mono">lang_english_text.xpps</span>. Тут він показаний групами за префіксом ID — це лише групування для зручності, дані не змінюються.</p>
      <div className="relative"><Search size={14} className="absolute left-2.5 top-3 text-muted" /><input className={inputCls + ' pl-8'} placeholder="Пошук групи…" value={q} onChange={(e) => setQ(e.target.value)} /></div>
      {groups.map(([root, items]) => (
        <div key={root} className="rounded-xl border border-border bg-surface">
          <button className="flex w-full items-center gap-2 px-3 py-2.5 text-left text-[13px] font-semibold" onClick={() => setOpen({ ...open, [root]: !open[root] })}>
            {open[root] ? <ChevronDown size={15} /> : <ChevronRight size={15} />}<span className="font-mono">{root}_*</span><span className="text-muted">({items.reduce((n, i) => n + i.total, 0)})</span>
          </button>
          {open[root] && items.map((p) => { const pct = p.total ? Math.round((p.translated * 1000) / p.total) / 10 : 0; return (
            <button key={p.prefix} onClick={() => { app.setFilters({ prefix: p.prefix }); app.setPage('editor') }} className="grid w-full grid-cols-[22px_1fr_70px_160px_52px] items-center gap-3 border-t border-border/60 px-4 py-1.5 text-left text-[12.5px] hover:bg-elevated/60">
              <FileText size={14} className="text-muted" /><span className="font-mono">{p.prefix}</span><span className="text-right text-fg2">{p.total}</span><Progress value={pct} /><span className="text-right text-fg2">{pct}%</span>
            </button>) })}
        </div>))}
    </div></div>
  )
}
