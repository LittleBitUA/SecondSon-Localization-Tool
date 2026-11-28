import { ArrowRight, FilePlus2, FolderOpen, PlayCircle, ShieldCheck, Zap } from 'lucide-react'
import { useEffect } from 'react'
import { openProjectDialog, openProjectFromPath } from '../../lib/actions'
import { useApp } from '../../store/app'
import { useSettings } from '../../store/settings'
import { Button, Progress } from '../../components/ui'
import { LogoMark } from '../../components/layout/Logo'

export function OverviewPage({ onNew, onQuick }: { onNew: () => void; onQuick: () => void }) {
  const app = useApp()
  const { s } = useSettings()
  const p = app.project
  useEffect(() => { app.refreshStats(true) }, [p?.dbPath]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!p) {
    return (
      <div className="relative flex h-full items-center justify-center overflow-auto">
        <div className="fx-smoke pointer-events-none absolute inset-0" />
        <div className="relative w-[620px] max-w-[92%] rounded-2xl border border-border bg-surface/90 p-8 shadow-2xl">
          <div className="mb-5 flex items-center gap-4"><LogoMark size={56} /><div><h1 className="text-[24px] font-bold">SecondSon Localization Studio</h1><p className="text-[13px] text-fg2">Професійний редактор перекладу для inFAMOUS: Second Son</p></div></div>
          <div className="flex flex-wrap gap-3"><Button variant="primary" onClick={onQuick}><Zap size={16} /> Швидка збірка з TXT</Button><Button onClick={onNew}><FilePlus2 size={16} /> Новий проєкт</Button><Button onClick={openProjectDialog}><FolderOpen size={16} /> Відкрити проєкт</Button></div>
          <p className="mt-3 text-[12.5px] text-muted">Лише редагуєте TXT, як раніше? «Швидка збірка» робить із нього файл для гри однією кнопкою. Проєкт потрібен для зручного редактора, глосарія та перевірок.</p>
          {s.recent.length > 0 && (
            <div className="mt-6"><div className="mb-2 text-[12px] uppercase tracking-wider text-muted">Нещодавні проєкти</div>
              {s.recent.map((r) => <button key={r} onClick={() => openProjectFromPath(r)} className="mb-1 flex w-full items-center justify-between rounded-md border border-border px-3 py-2 text-left text-[13px] hover:border-accent/60 hover:bg-elevated"><span className="truncate">{r}</span><ArrowRight size={14} className="text-muted" /></button>)}
            </div>)}
        </div>
      </div>
    )
  }
  const st = app.stats
  const bar = (label: string, pct: number, n: number, color: string) => (
    <div><div className="mb-1 flex items-end justify-between"><span className="text-[13px] text-fg2">{label}</span><span className="text-[13px]"><b className="text-[20px] text-fg">{pct}%</b> <span className="text-muted">({n})</span></span></div><Progress value={pct} segments={[{ v: pct, color }]} className="h-2" /></div>
  )
  return (
    <div className="relative h-full overflow-auto p-6">
      <div className="fx-smoke pointer-events-none absolute inset-0 opacity-60" />
      <div className="relative mx-auto max-w-5xl space-y-5">
        <div><h1 className="text-[22px] font-bold">{p.name}</h1><p className="selectable text-[12px] text-muted">{p.dbPath}</p></div>
        {st ? (
          <div className="grid grid-cols-3 gap-4">
            <Card>{bar('Перекладено', st.translatedPct, st.translated + st.edited + st.confirmed, '#5dadff')}</Card>
            <Card>{bar('Відредаговано', st.editedPct, st.edited + st.confirmed, '#a78bfa')}</Card>
            <Card>{bar('Підтверджено', st.confirmedPct, st.confirmed, '#42c98a')}</Card>
          </div>
        ) : null}
        <div className="grid grid-cols-4 gap-4">
          <Stat label="Сегментів" v={st?.total} /><Stat label="Не перекладено" v={st?.untranslated} /><Stat label="Слів EN / UA" v={st ? `${st.wordsEn.toLocaleString('uk-UA')} / ${st.wordsUa.toLocaleString('uk-UA')}` : undefined} /><Stat label="Відкритих QA-проблем" v={app.qaStale ? '—' : app.qa.filter((q) => q.level !== 'hint').length} />
        </div>
        <div className="flex flex-wrap gap-3">
          <Button variant="primary" onClick={() => { app.setFilters({ statuses: [0] }); app.setPage('editor') }}><PlayCircle size={16} /> Продовжити переклад</Button>
          <Button onClick={() => { app.setPage('qa'); app.runQa() }}><ShieldCheck size={16} /> Перевірити якість</Button>
          <Button onClick={() => app.setPage('export')}>Експорт і установка в гру</Button>
          {(!p.enOk || !p.ruOk) && <Button onClick={() => app.setRelinkOpen(true)}>Вказати файли проєкту…</Button>}
        </div>
        <Card>
          <div className="mb-2 text-[13px] font-semibold">Джерела проєкту</div>
          <dl className="grid grid-cols-[150px_1fr] gap-y-1 text-[12.5px]"><dt className="text-muted">Англійський XPPS</dt><dd className="selectable flex items-center gap-2 truncate">{p.enOk ? '✓' : '✕ не знайдено —'} {p.enPath}</dd><dt className="text-muted">SHA-256 джерела</dt><dd className="selectable truncate font-mono">{p.sourceSha256}</dd><dt className="text-muted">Російський XPPS</dt><dd className="selectable flex items-center gap-2 truncate">{p.ruOk ? '✓' : '✕ не знайдено —'} {p.ruPath}</dd><dt className="text-muted">Тека гри</dt><dd className="selectable truncate">{p.gamePath || 'не вказано (Експорт → Установка)'}</dd></dl>
        </Card>
      </div>
    </div>
  )
}
const Card = ({ children }: { children: React.ReactNode }) => <div className="rounded-xl border border-border bg-surface/90 p-4">{children}</div>
const Stat = ({ label, v }: { label: string; v?: number | string }) => <Card><div className="text-[12px] text-muted">{label}</div><div className="mt-1 text-[24px] font-semibold">{v ?? '—'}</div></Card>
