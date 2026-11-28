import * as DM from '@radix-ui/react-dropdown-menu'
import { Check, ChevronRight } from 'lucide-react'
import type { ReactNode } from 'react'
import { api } from '../../lib/api'
import { backupNow, exportPTxt, exportTextDialog, extractTxtFromXpps, importTextDialog, openProjectDialog, openProjectFromPath } from '../../lib/actions'
import { useApp } from '../../store/app'
import { useSettings } from '../../store/settings'

const contentCls = 'z-[120] min-w-[230px] rounded-lg border border-border bg-elevated p-1 shadow-2xl'
const itemCls = 'flex cursor-default select-none items-center justify-between gap-6 rounded px-2.5 py-1.5 text-[13px] text-fg outline-none data-[highlighted]:bg-accent/20 data-[disabled]:opacity-40'

function Item({ children, onSelect, hint, disabled, checked }: { children: ReactNode; onSelect?: () => void; hint?: string; disabled?: boolean; checked?: boolean }) {
  return (
    <DM.Item className={itemCls} onSelect={onSelect} disabled={disabled}>
      <span className="flex items-center gap-2">{checked !== undefined && <span className="w-3.5">{checked && <Check size={13} className="text-accent" />}</span>}{children}</span>
      {hint && <span className="kbd">{hint}</span>}
    </DM.Item>
  )
}
const Sep = () => <DM.Separator className="my-1 h-px bg-border" />

function Menu({ label, children }: { label: string; children: ReactNode }) {
  return (
    <DM.Root>
      <DM.Trigger className="rounded px-3 py-1.5 text-[13px] text-fg2 outline-none transition-colors hover:bg-elevated hover:text-fg data-[state=open]:bg-elevated data-[state=open]:text-fg">{label}</DM.Trigger>
      <DM.Portal>
        <DM.Content className={contentCls} sideOffset={4} align="start">{children}</DM.Content>
      </DM.Portal>
    </DM.Root>
  )
}

export function MenuBar({ onNewProject, onQuick, onQuickP, onAbout }: { onNewProject: () => void; onQuick: () => void; onQuickP: () => void; onAbout: () => void }) {
  const app = useApp()
  const { s, set, resetLayout } = useSettings()
  const has = !!app.project
  const hk = s.hotkeys
  return (
    <div className="relative z-20 flex h-9 shrink-0 items-center gap-0.5 border-b border-border bg-surface/95 px-2" role="menubar">
      <Menu label="Файл">
        <Item onSelect={onQuick}>Швидка збірка з TXT…</Item>
        <Item onSelect={exportPTxt}>Експорт _P → TXT (режим фото, трафарети)…</Item>
        <Item onSelect={onQuickP}>Імпорт _P: TXT → збірка й установка…</Item>
        <Item onSelect={extractTxtFromXpps}>Витягнути TXT з XPPS (напр. lang_english_text_p.xpps)…</Item>
        <Sep />
        <Item onSelect={onNewProject}>Новий проєкт…</Item>
        <Item onSelect={openProjectDialog}>Відкрити проєкт…</Item>
        <DM.Sub>
          <DM.SubTrigger className={itemCls} disabled={!s.recent.length}>Нещодавні <ChevronRight size={14} /></DM.SubTrigger>
          <DM.Portal><DM.SubContent className={contentCls} sideOffset={6}>
            {s.recent.map((p) => <Item key={p} onSelect={() => openProjectFromPath(p)}>{p.split(/[\\/]/).pop()}</Item>)}
          </DM.SubContent></DM.Portal>
        </DM.Sub>
        <Sep />
        <Item disabled={!has} onSelect={backupNow}>Зберегти резервну копію</Item>
        <Item disabled={!has} onSelect={() => app.setPage('export')} hint="">Експорт і установка…</Item>
        <Sep />
        <Item disabled={!has} onSelect={() => importTextDialog('txt')}>Імпорт TXT…</Item>
        <Item disabled={!has} onSelect={() => importTextDialog('json')}>Імпорт JSON…</Item>
        <Item disabled={!has} onSelect={() => importTextDialog('tsv')}>Імпорт TSV…</Item>
        <Item disabled={!has} onSelect={() => importTextDialog('csv')}>Імпорт CSV (FL.csv)…</Item>
        <Item disabled={!has} onSelect={() => exportTextDialog('txt')}>Експорт TXT…</Item>
        <Item disabled={!has} onSelect={() => exportTextDialog('json')}>Експорт JSON…</Item>
        <Item disabled={!has} onSelect={() => exportTextDialog('tsv')}>Експорт TSV…</Item>
        <Sep />
        <Item onSelect={() => app.project && api.projectClose().then(() => app.setProject(null))} disabled={!has}>Закрити проєкт</Item>
      </Menu>
      <Menu label="Редагування">
        <Item disabled={!app.undoStack.length} onSelect={app.undo} hint={hk.undo}>Скасувати</Item>
        <Item disabled={!app.redoStack.length} onSelect={app.redo} hint={hk.redo}>Повторити</Item>
        <Sep />
        <Item disabled={!has} onSelect={() => app.setPage('editor')} hint={hk.find}>Пошук у списку</Item>
        <Item disabled={!has} onSelect={() => app.setPage('search')} hint={hk.replace}>Пошук і заміна…</Item>
        <Item disabled={!has} onSelect={() => app.setPage('search')} hint={hk.globalSearch}>Глобальний пошук…</Item>
      </Menu>
      <Menu label="Проєкт">
        <Item disabled={!has} onSelect={() => app.setPage('overview')}>Огляд проєкту</Item>
        <Item disabled={!has} onSelect={() => app.setRelinkOpen(true)}>Файли проєкту…</Item>
        <Item disabled={!has} onSelect={() => { app.setPage('qa'); app.runQa() }} hint={hk.nextQa}>Запустити перевірку якості</Item>
        <Item disabled={!has} onSelect={() => app.setPage('stats')}>Статистика</Item>
        <Item disabled={!has} onSelect={() => app.setPage('history')}>Історія змін</Item>
      </Menu>
      <Menu label="Інструменти">
        <Item disabled={!has} onSelect={() => app.setPage('glossary')}>Глосарій</Item>
        <Item disabled={!has} onSelect={() => app.setPage('tm')}>Пам'ять перекладів</Item>
        <Item disabled={!has} onSelect={() => api.tmRebuild().then((n) => app.toast('ok', `У пам'яті перекладів ${n} пар`))}>Оновити ТМ із підтверджених</Item>
        <Item disabled={!has} onSelect={() => app.setPage('export')}>Збірка шрифтів і установка в гру…</Item>
        <Item disabled={!has} onSelect={() => app.setLangsOpen(true)}>Розпакувати інші мови гри для звірки…</Item>
      </Menu>
      <Menu label="Перегляд">
        <Item checked={s.rightOpen} onSelect={() => set({ rightOpen: !s.rightOpen })} hint={hk.toggleRight}>Права панель</Item>
        <Item checked={s.bottomOpen} onSelect={() => set({ bottomOpen: !s.bottomOpen })} hint={hk.toggleBottom}>Нижня панель</Item>
        <Item checked={!s.sidebarCollapsed} onSelect={() => set({ sidebarCollapsed: !s.sidebarCollapsed })}>Бічна панель</Item>
        <Sep />
        <Item checked={s.fx} onSelect={() => set({ fx: !s.fx })}>Декоративні ефекти</Item>
        <Item checked={s.anim} onSelect={() => set({ anim: !s.anim })}>Анімації</Item>
        <Item checked={s.showWhitespace} onSelect={() => set({ showWhitespace: !s.showWhitespace })}>Показувати службові символи</Item>
        <Sep />
        <Item onSelect={resetLayout}>Скинути розташування панелей</Item>
      </Menu>
      <Menu label="Довідка">
        <Item onSelect={() => app.setPage('settings')}>Гарячі клавіші</Item>
        <Item onSelect={onAbout}>Про програму</Item>
      </Menu>
    </div>
  )
}
