import clsx from 'clsx'
import { BarChart3, BookOpen, Type, Download, FileText, FolderTree, History, LayoutDashboard, Languages, PanelLeftClose, PanelLeftOpen, Search, Settings, ShieldCheck, Database } from 'lucide-react'
import { useApp } from '../../store/app'
import type { PageId } from '../../store/app'
import { useSettings } from '../../store/settings'
import { IconButton, Tip } from '../ui'
import { Wordmark } from './Logo'

const NAV: { id: PageId; label: string; icon: typeof FileText }[] = [
  { id: 'overview', label: 'Огляд проєкту', icon: LayoutDashboard },
  { id: 'editor', label: 'Редактор перекладу', icon: Languages },
  { id: 'files', label: 'Файли', icon: FolderTree },
  { id: 'glossary', label: 'Глосарій', icon: BookOpen },
  { id: 'tm', label: "Пам'ять перекладів", icon: Database },
  { id: 'qa', label: 'Контроль якості', icon: ShieldCheck },
  { id: 'search', label: 'Пошук і заміна', icon: Search },
  { id: 'stats', label: 'Статистика', icon: BarChart3 },
  { id: 'history', label: 'Історія змін', icon: History },
  { id: 'fonts', label: 'Шрифти і гліфи', icon: Type },
  { id: 'export', label: 'Експорт', icon: Download },
]

export function Sidebar() {
  const page = useApp((s) => s.page)
  const setPage = useApp((s) => s.setPage)
  const qa = useApp((s) => s.qa)
  const project = useApp((s) => s.project)
  const collapsed = useSettings((s) => s.s.sidebarCollapsed)
  const setS = useSettings((s) => s.set)
  const issues = qa.filter((q) => q.level === 'critical' || q.level === 'error' || q.level === 'warning').length

  const item = (id: PageId, label: string, Icon: typeof FileText, badge?: number) => {
    const active = page === id
    const btn = (
      <button
        key={id}
        onClick={() => setPage(id)}
        disabled={!project && id !== 'settings' && id !== 'overview'}
        aria-current={active ? 'page' : undefined}
        className={clsx(
          'relative flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-[13.5px] transition-colors disabled:opacity-35',
          active ? 'bg-gradient-to-r from-accent/25 to-accent/5 text-fg' : 'text-fg2 hover:bg-elevated hover:text-fg',
          collapsed && 'justify-center px-0',
        )}
      >
        {active && <span className="absolute left-0 top-1.5 h-[calc(100%-12px)] w-[3px] rounded-r bg-accent" />}
        <Icon size={18} className={active ? 'text-accent' : ''} />
        {!collapsed && <span className="flex-1 truncate">{label}</span>}
        {!collapsed && badge ? <span className="rounded-full bg-accent px-1.5 text-[11px] font-bold text-black">{badge}</span> : null}
      </button>
    )
    return collapsed ? <Tip key={id} label={label} side="right">{btn}</Tip> : btn
  }

  return (
    <aside className={clsx('relative flex shrink-0 flex-col border-r border-border bg-surface transition-[width]', collapsed ? 'w-[58px]' : 'w-[236px]')}>
      <div className="fx-smoke pointer-events-none absolute inset-x-0 bottom-0 h-72 opacity-90" />
      <div className={clsx('relative flex h-[84px] items-center border-b border-border', collapsed ? 'justify-center' : 'px-4')}>
        <Wordmark compact={collapsed} />
      </div>
      <nav className="relative flex-1 space-y-0.5 overflow-auto p-2">
        {NAV.map((n) => item(n.id, n.label, n.icon, n.id === 'qa' ? issues : undefined))}
        <div className="my-2 border-t border-border" />
        {item('settings', 'Налаштування', Settings)}
      </nav>
      <div className={clsx('relative flex p-2', collapsed ? 'justify-center' : 'justify-end')}>
        <IconButton label={collapsed ? 'Розгорнути панель' : 'Згорнути панель'} onClick={() => setS({ sidebarCollapsed: !collapsed })}>
          {collapsed ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
        </IconButton>
      </div>
    </aside>
  )
}
