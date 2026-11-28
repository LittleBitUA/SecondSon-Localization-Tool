import { Download, RefreshCw, Search, Trash2, Upload } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { api, pickFile, pickSave } from '../../lib/api'
import { toDisplay } from '../../lib/text'
import type { TmMatch } from '../../lib/types'
import { useApp } from '../../store/app'
import { Badge, Button, Empty, inputCls } from '../../components/ui'

export function TmPage() {
  const app = useApp()
  const [q, setQ] = useState('')
  const [rows, setRows] = useState<TmMatch[]>([])
  const [count, setCount] = useState(0)
  const [conf, setConf] = useState<[string, string[]][]>([])
  const reload = useCallback(async () => {
    const [r, c, k] = await Promise.all([api.tmSearch(q), api.tmCount(), api.tmConflicts()])
    setRows(r); setCount(c); setConf(k)
  }, [q])
  useEffect(() => { reload().catch((e) => app.toast('err', e.message)) }, [reload]) // eslint-disable-line react-hooks/exhaustive-deps
  const imp = async () => { const p = await pickFile([{ name: 'TMX', extensions: ['tmx'] }], 'Імпорт TMX'); if (!p) return; try { const [a, s] = await api.tmImport(p); app.toast('ok', `Імпорт TMX: додано ${a}, пропущено ${s}`); app.journal('ok', `ТМ: імпорт ${p}`); reload() } catch (e) { app.toast('err', (e as Error).message) } }
  const exp = async () => { const p = await pickSave('memory.tmx', [{ name: 'TMX', extensions: ['tmx'] }]); if (!p) return; try { const n = await api.tmExport(p); app.toast('ok', `Експортовано ${n} пар`) } catch (e) { app.toast('err', (e as Error).message) } }
  return (
    <div className="flex h-full flex-col p-6"><div className="mx-auto flex min-h-0 w-full max-w-6xl flex-1 flex-col gap-3">
      <div className="flex items-center gap-2"><h1 className="mr-4 whitespace-nowrap text-[20px] font-bold">Пам'ять перекладів</h1><Badge color="#ff6a1a">{count} пар</Badge>
        <div className="relative flex-1"><Search size={14} className="absolute left-2.5 top-3 text-muted" /><input className={inputCls + ' pl-8'} placeholder="Пошук в англійському та українському тексті…" value={q} onChange={(e) => setQ(e.target.value)} /></div>
        <Button onClick={async () => { const n = await api.tmRebuild(); app.toast('ok', `У пам'яті ${n} пар`); reload() }}><RefreshCw size={15} /> З підтверджених</Button>
        <Button onClick={imp}><Upload size={15} /> Імпорт TMX</Button><Button onClick={exp}><Download size={15} /> Експорт TMX</Button></div>
      {conf.length > 0 && <div className="rounded-md border border-warn/40 bg-warn/10 px-3 py-2 text-[12.5px] text-warn">Суперечливі переклади однакового рядка: {conf.length}. Приклад: «{conf[0][0]}» → {conf[0][1].join(' / ')}</div>}
      <div className="min-h-0 flex-1 overflow-auto rounded-xl border border-border bg-surface">
        {rows.length === 0 ? <Empty title="Пам'ять порожня">Пари додаються, коли ви підтверджуєте сегмент (Ctrl+Enter), або імпортуються з TMX. Підказки з'являються у правій панелі «ТМ» із відсотком подібності.</Empty> : (
          <table className="w-full text-[13px]"><thead className="sticky top-0 bg-surface text-left text-[12px] text-muted"><tr><th className="w-1/2 px-3 py-2">EN</th><th>UA</th><th className="w-12" /></tr></thead>
            <tbody>{rows.map((m) => <tr key={m.id} className="border-t border-border/60"><td className="selectable px-3 py-2 text-fg2">{toDisplay(m.src)}</td><td className="selectable">{toDisplay(m.tgt)}</td><td><button className="px-2 text-muted hover:text-err" aria-label="Видалити" onClick={async () => { await api.tmDelete(m.id); reload() }}><Trash2 size={14} /></button></td></tr>)}</tbody></table>)}
      </div>
      <p className="text-[12px] text-muted">Повтори тексту ніколи не перезаписують переклад автоматично: пам'ять лише пропонує варіанти. Різні переклади одного джерела зберігаються як окремі варіанти.</p>
    </div></div>
  )
}
