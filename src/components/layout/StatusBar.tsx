import { CheckCircle2, AlertTriangle, Loader2 } from 'lucide-react'
import { useApp } from '../../store/app'

export function StatusBar() {
  const { project, stats, qa, saveState, qaStale } = useApp()
  const n = (l: string) => qa.filter((q) => q.level === l).length
  const err = n('critical') + n('error')
  return (
    <footer className="flex h-8 shrink-0 items-center gap-5 border-t border-border bg-surface px-4 text-[12px] text-fg2">
      <span className="flex items-center gap-1.5">
        {saveState === 'saving' ? <Loader2 size={13} className="spin text-warn" /> : <CheckCircle2 size={13} className={saveState === 'error' ? 'text-err' : 'text-ok'} />}
        {project ? `Проєкт: ${project.name}` : 'Проєкт не відкрито'}
      </span>
      {stats && (
        <>
          <span>Сегментів: <b className="text-fg">{stats.total.toLocaleString('uk-UA')}</b></span>
          <span>Перекладено: <b className="text-fg">{stats.translated + stats.edited + stats.confirmed}</b> ({stats.translatedPct}%)</span>
          <span>Відредаговано: <b className="text-fg">{stats.edited + stats.confirmed}</b> ({stats.editedPct}%)</span>
          <span>Підтверджено: <b className="text-fg">{stats.confirmed}</b> ({stats.confirmedPct}%)</span>
        </>
      )}
      <span className="flex-1" />
      <span className="flex items-center gap-1.5">
        <AlertTriangle size={13} className={err ? 'text-err' : 'text-muted'} />
        {qaStale && !qa.length ? 'QA: ще не запускалась' : `QA: ${err} помилок, ${n('warning')} попереджень, ${n('hint')} рекомендацій${qaStale ? ' (застаріло)' : ''}`}
      </span>
    </footer>
  )
}
