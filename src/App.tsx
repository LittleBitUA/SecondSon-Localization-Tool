import { useCallback, useEffect, useMemo, useState } from 'react'
import { api, inTauri } from './lib/api'
import { backupNow, openProjectFromPath } from './lib/actions'
import { useHotkeys } from './lib/hotkeys'
import { STATUS } from './lib/types'
import { useApp } from './store/app'
import { useSettings } from './store/settings'
import { Header } from './components/layout/Header'
import { MenuBar } from './components/layout/MenuBar'
import { Sidebar } from './components/layout/Sidebar'
import { StatusBar } from './components/layout/StatusBar'
import { Modal, Toasts, Button } from './components/ui'
import { LogoMark } from './components/layout/Logo'
import { bus } from './features/editor/bus'
import { EditorPage } from './features/editor/EditorPage'
import { editorApi } from './features/editor/SegmentEditor'
import { tableApi } from './features/editor/SegmentTable'
import { FontsPage } from './features/fonts/FontsPage'
import { ExportPage } from './features/export/ExportPage'
import { GlossaryPage } from './features/glossary/GlossaryPage'
import { FilesPage } from './features/project/FilesPage'
import { OverviewPage } from './features/project/OverviewPage'
import { ProjectDialog } from './features/project/ProjectDialog'
import { QuickBuildDialog } from './features/project/QuickBuild'
import { RelinkDialog } from './features/project/RelinkDialog'
import { LangsDialog } from './features/project/LangsDialog'
import { QaPage } from './features/qa/QaPage'
import { HistoryPage } from './features/search/HistoryPage'
import { SearchPage } from './features/search/SearchPage'
import { SettingsPage } from './features/settings/SettingsPage'
import { StatsPage } from './features/stats/StatsPage'
import { TmPage } from './features/tm/TmPage'

export default function App() {
  const app = useApp()
  const { s, set, load, loaded } = useSettings()
  const [newOpen, setNewOpen] = useState(false)
  const [about, setAbout] = useState(false)
  const [quick, setQuick] = useState(false)
  const [quickP, setQuickP] = useState(false)
  const [version, setVersion] = useState('')

  useEffect(() => { load(); if (inTauri()) api.version().then(setVersion).catch(() => {}) }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // periodic backups of the project database
  useEffect(() => {
    if (!app.project || !s.backupMinutes) return
    const t = setInterval(() => { backupNow() }, s.backupMinutes * 60_000)
    return () => clearInterval(t)
  }, [app.project, s.backupMinutes]) // eslint-disable-line react-hooks/exhaustive-deps

  // warn before closing with unsaved edits
  useEffect(() => {
    const h = (e: BeforeUnloadEvent) => { if (useApp.getState().saveState === 'unsaved' || useApp.getState().saveState === 'saving') { e.preventDefault(); e.returnValue = '' } }
    window.addEventListener('beforeunload', h)
    return () => window.removeEventListener('beforeunload', h)
  }, [])

  const select = useCallback(async (dir: 1 | -1) => {
    await editorApi.flush()
    const ids = tableApi.loadedIds?.() ?? []
    const i = ids.indexOf(useApp.getState().selectedId ?? -1)
    const n = ids[Math.max(0, Math.min(ids.length - 1, i + dir))]
    if (n != null) useApp.getState().select(n)
  }, [])

  const handlers = useMemo(() => ({
    save: async () => { await editorApi.flush(); const r = await backupNow(); if (r) app.toast('ok', 'Збережено (зміни вже в базі). Резервна копія створена.') },
    undo: () => app.undo(),
    redo: () => app.redo(),
    find: () => { app.setPage('editor'); setTimeout(() => (document.getElementById('segment-search') as HTMLInputElement | null)?.focus(), 50) },
    replace: () => { app.setPage('search'); setTimeout(() => (document.getElementById('global-search') as HTMLInputElement | null)?.focus(), 50) },
    globalSearch: () => { app.setPage('search'); setTimeout(() => (document.getElementById('global-search') as HTMLInputElement | null)?.focus(), 50) },
    confirm: () => bus.emit('confirm'),
    copySource: () => bus.emit('copy-source'),
    toggleLock: () => bus.emit('toggle-lock'),
    togglePin: () => bus.emit('toggle-pin'),
    nextSegment: () => select(1),
    prevSegment: () => select(-1),
    nextUntranslated: async () => {
      await editorApi.flush()
      const r = await api.segments({ ...app.query(), statuses: [STATUS.UNTRANSLATED], limit: 50 })
      const cur = useApp.getState().selectedId ?? 0
      const n = r.rows.find((x) => x.id !== cur) ?? r.rows[0]
      if (n) app.gotoSegment(n.id)
    },
    nextQa: async () => {
      if (useApp.getState().qaStale) await app.runQa()
      const list = useApp.getState().qa.filter((q) => q.level !== 'hint')
      if (!list.length) return app.toast('ok', 'Помилок і попереджень немає')
      const cur = useApp.getState().selectedId
      const idx = list.findIndex((q) => q.segmentId === cur)
      app.gotoSegment(list[(idx + 1) % list.length].segmentId)
    },
    gotoId: () => { const v = window.prompt('Перейти до ID сегмента:'); if (v && /^\d+$/.test(v.trim())) app.gotoSegment(Number(v.trim())) },
    toggleRight: () => set({ rightOpen: !s.rightOpen }),
    toggleBottom: () => set({ bottomOpen: !s.bottomOpen }),
  }), [app, s.rightOpen, s.bottomOpen, set, select])
  useHotkeys(s.hotkeys, handlers)

  // reopen the last project automatically
  useEffect(() => {
    if (loaded && inTauri() && !useApp.getState().project && s.recent[0]) {
      api.exists(s.recent[0]).then((ok) => { if (ok) openProjectFromPath(s.recent[0]) }).catch(() => {})
    }
  }, [loaded]) // eslint-disable-line react-hooks/exhaustive-deps

  const page = app.page
  const body = (() => {
    if (!app.project && page !== 'settings') return <OverviewPage onNew={() => setNewOpen(true)} onQuick={() => setQuick(true)} />
    switch (page) {
      case 'overview': return <OverviewPage onNew={() => setNewOpen(true)} onQuick={() => setQuick(true)} />
      case 'editor': return <EditorPage />
      case 'files': return <FilesPage />
      case 'glossary': return <GlossaryPage />
      case 'tm': return <TmPage />
      case 'qa': return <QaPage />
      case 'search': return <SearchPage />
      case 'stats': return <StatsPage />
      case 'history': return <HistoryPage />
      case 'fonts': return <FontsPage />
      case 'export': return <ExportPage />
      case 'settings': return <SettingsPage />
    }
  })()

  return (
    <div className="flex h-full flex-col">
      <MenuBar onNewProject={() => setNewOpen(true)} onQuick={() => setQuick(true)} onQuickP={() => setQuickP(true)} onAbout={() => setAbout(true)} />
      <div className="flex min-h-0 flex-1">
        <Sidebar />
        <div className="flex min-w-0 flex-1 flex-col">
          <Header />
          <main className="flex min-h-0 flex-1 flex-col">{body}</main>
        </div>
      </div>
      <StatusBar />
      <ProjectDialog open={newOpen} onOpenChange={setNewOpen} />
      <QuickBuildDialog open={quick} onOpenChange={setQuick} />
      <QuickBuildDialog open={quickP} onOpenChange={setQuickP} kind="p" />
      <RelinkDialog />
      <LangsDialog />
      <Modal open={about} onOpenChange={setAbout} title="Про програму" footer={<Button onClick={() => setAbout(false)}>Закрити</Button>}>
        <div className="flex items-center gap-4"><LogoMark size={54} /><div><div className="text-[16px] font-bold">SecondSon Localization Studio</div><div className="text-[12.5px] text-fg2">Версія {version || '0.1.0'} · Tauri 2 · React · SQLite · Rust</div></div></div>
        <p className="mt-3 text-[12.5px] text-fg2">Редактор перекладу для inFAMOUS: Second Son (PS4, CUSA00004). Фанатський інструмент: не пов'язаний із Sony Interactive Entertainment чи Sucker Punch Productions; назви та матеріали гри належать їхнім власникам. Програма не містить ігрових файлів.</p>
      </Modal>
      <Toasts items={app.toasts} onClose={app.dismissToast} />
    </div>
  )
}
