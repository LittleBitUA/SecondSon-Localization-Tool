import { AlertTriangle, Redo2, Save, Undo2, Upload } from 'lucide-react'
import { useApp } from '../../store/app'
import { Button, IconButton, Progress, selectCls } from '../ui'
import { backupNow } from '../../lib/actions'

export function Header() {
  const app = useApp()
  const p = app.project
  const st = app.stats
  const unsaved = app.saveState === 'saving' || app.saveState === 'unsaved'
  const open = app.qa.filter((q) => q.level !== 'hint').length
  return (
    <header className="fx-skyline relative flex h-[58px] shrink-0 items-center gap-3 border-b border-border bg-surface/90 px-4">
      <div className="min-w-0">
        <div className="truncate text-[15px] font-semibold">{p ? p.name : 'Проєкт не відкрито'}</div>
        <div className="text-[11.5px] text-muted">Localization Studio</div>
      </div>
      <div className="ml-4 flex items-center gap-2 text-[12px] text-fg2">
        <span>Файл:</span>
        <select
          className={selectCls + ' h-8 max-w-[240px]'}
          value={app.filters.prefix ?? ''}
          disabled={!p}
          onChange={(e) => { app.setFilters({ prefix: e.target.value || null }); app.setPage('editor') }}
          aria-label="Віртуальний файл (група за префіксом ID)"
        >
          <option value="">Усі ({p?.total ?? 0})</option>
          {p?.prefixes.map((x) => <option key={x.prefix} value={x.prefix}>{x.prefix} ({x.total})</option>)}
        </select>
      </div>
      <div className="ml-3 flex w-[230px] items-center gap-2 text-[12px] text-fg2">
        <span>Прогрес:</span>
        <span className="w-12 font-semibold text-fg">{st ? `${st.translatedPct}%` : '—'}</span>
        <Progress value={st?.translatedPct ?? 0} className="flex-1" />
      </div>
      <div className="flex-1" />
      <IconButton label="Скасувати" onClick={app.undo} disabled={!app.undoStack.length}><Undo2 size={17} /></IconButton>
      <IconButton label="Повторити" onClick={app.redo} disabled={!app.redoStack.length}><Redo2 size={17} /></IconButton>
      <Button disabled={!p} onClick={async () => { const r = await backupNow(); if (r) app.toast('ok', `Збережено. Резервна копія:\n${r}`) }}>
        <Save size={15} /> Зберегти
        <span className={`ml-1 h-2 w-2 rounded-full ${unsaved ? 'bg-warn' : app.saveState === 'error' ? 'bg-err' : 'bg-ok'}`} title={unsaved ? 'Зберігається…' : 'Усі зміни записано в базу'} />
      </Button>
      <Button disabled={!p} onClick={() => { app.setPage('qa'); app.runQa() }} className={open ? 'border-warn/50 text-warn' : ''}>
        <AlertTriangle size={15} /> QA{app.qaStale ? '' : ` (${open})`}
      </Button>
      <Button variant="secondary" disabled={!p} onClick={() => app.setPage('export')}>
        <Upload size={15} /> Експорт
      </Button>
    </header>
  )
}
