import * as RDialog from '@radix-ui/react-dialog'
import * as RTooltip from '@radix-ui/react-tooltip'
import * as RSwitch from '@radix-ui/react-switch'
import clsx from 'clsx'
import { Loader2, X } from 'lucide-react'
import { useCallback, useRef } from 'react'
import type { ButtonHTMLAttributes, ReactNode } from 'react'

type BtnVariant = 'primary' | 'secondary' | 'ghost' | 'danger'
export function Button({ variant = 'secondary', size = 'md', className, loading, children, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: BtnVariant; size?: 'sm' | 'md'; loading?: boolean }) {
  return (
    <button
      {...p}
      disabled={p.disabled || loading}
      className={clsx(
        'inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-md font-medium transition-colors select-none disabled:opacity-45 disabled:cursor-not-allowed',
        size === 'sm' ? 'h-7 px-2.5 text-[12px]' : 'h-9 px-3.5 text-[13px]',
        variant === 'primary' && 'bg-accent text-black hover:bg-accent-hover glow-accent',
        variant === 'secondary' && 'bg-elevated text-fg border border-border hover:border-accent/60 hover:bg-[#232831]',
        variant === 'ghost' && 'text-fg2 hover:text-fg hover:bg-elevated',
        variant === 'danger' && 'bg-err/15 text-err border border-err/40 hover:bg-err/25',
        className,
      )}
    >
      {loading && <Loader2 size={14} className="spin" />}
      {children}
    </button>
  )
}

export function IconButton({ label, children, className, active, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; active?: boolean }) {
  return (
    <Tip label={label}>
      <button
        {...p}
        aria-label={label}
        className={clsx('inline-flex h-8 w-8 items-center justify-center rounded-md text-fg2 transition-colors hover:bg-elevated hover:text-fg disabled:opacity-40', active && 'bg-elevated text-accent', className)}
      >
        {children}
      </button>
    </Tip>
  )
}

export function Tip({ label, children, side = 'bottom' }: { label: ReactNode; children: ReactNode; side?: 'top' | 'bottom' | 'left' | 'right' }) {
  return (
    <RTooltip.Provider delayDuration={450}>
      <RTooltip.Root>
        <RTooltip.Trigger asChild>{children}</RTooltip.Trigger>
        <RTooltip.Portal>
          <RTooltip.Content side={side} sideOffset={6} className="z-[100] rounded-md border border-border bg-elevated px-2 py-1 text-[12px] text-fg shadow-xl">
            {label}
          </RTooltip.Content>
        </RTooltip.Portal>
      </RTooltip.Root>
    </RTooltip.Provider>
  )
}

export const Kbd = ({ children }: { children: ReactNode }) => <span className="kbd">{children}</span>

export function Badge({ children, color = '#a0a6b0', className }: { children: ReactNode; color?: string; className?: string }) {
  return (
    <span className={clsx('inline-flex items-center rounded px-1.5 py-[1px] text-[11px] font-medium', className)} style={{ color, background: `${color}22`, border: `1px solid ${color}55` }}>
      {children}
    </span>
  )
}

export function Progress({ value, className, segments }: { value: number; className?: string; segments?: { v: number; color: string }[] }) {
  return (
    <div className={clsx('h-1.5 w-full overflow-hidden rounded-full bg-border', className)} role="progressbar" aria-valuenow={Math.round(value)} aria-valuemin={0} aria-valuemax={100}>
      {segments ? (
        <div className="flex h-full">{segments.map((s, i) => <div key={i} style={{ width: `${s.v}%`, background: s.color }} />)}</div>
      ) : (
        <div className="h-full rounded-full bg-gradient-to-r from-accent-deep to-accent" style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
      )}
    </div>
  )
}

export function Spinner({ size = 16 }: { size?: number }) {
  return <Loader2 size={size} className="spin text-accent" />
}

export function Empty({ icon, title, children }: { icon?: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex h-full min-h-[140px] flex-col items-center justify-center gap-2 p-6 text-center">
      {icon && <div className="text-muted">{icon}</div>}
      <div className="text-[14px] font-medium text-fg2">{title}</div>
      {children && <div className="max-w-md text-[12.5px] text-muted">{children}</div>}
    </div>
  )
}

export function Switch({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label?: string }) {
  return (
    <RSwitch.Root checked={checked} onCheckedChange={onChange} aria-label={label} className="relative h-5 w-9 shrink-0 rounded-full border border-border bg-elevated transition-colors data-[state=checked]:border-accent data-[state=checked]:bg-accent/30">
      <RSwitch.Thumb className="block h-3.5 w-3.5 translate-x-[3px] rounded-full bg-fg2 transition-transform data-[state=checked]:translate-x-[18px] data-[state=checked]:bg-accent" />
    </RSwitch.Root>
  )
}

export function Modal({ open, onOpenChange, title, children, width = 520, footer }: { open: boolean; onOpenChange: (o: boolean) => void; title: string; children: ReactNode; width?: number; footer?: ReactNode }) {
  return (
    <RDialog.Root open={open} onOpenChange={onOpenChange}>
      <RDialog.Portal>
        <RDialog.Overlay className="fixed inset-0 z-50 bg-black/60 backdrop-blur-[1px]" />
        <RDialog.Content style={{ width }} className="fixed left-1/2 top-1/2 z-50 max-h-[86vh] max-w-[94vw] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-xl border border-border bg-surface shadow-2xl" aria-describedby={undefined}>
          <div className="flex items-center justify-between border-b border-border px-4 py-3">
            <RDialog.Title className="text-[15px] font-semibold">{title}</RDialog.Title>
            <RDialog.Close className="rounded p-1 text-fg2 hover:bg-elevated hover:text-fg" aria-label="Закрити"><X size={16} /></RDialog.Close>
          </div>
          <div className="max-h-[66vh] overflow-auto p-4">{children}</div>
          {footer && <div className="flex justify-end gap-2 border-t border-border px-4 py-3">{footer}</div>}
        </RDialog.Content>
      </RDialog.Portal>
    </RDialog.Root>
  )
}

export const inputCls = 'h-9 w-full rounded-md border border-border bg-bg px-2.5 text-[13px] text-fg placeholder:text-muted outline-none focus:border-accent'
export const selectCls = 'h-9 rounded-md border border-border bg-elevated px-2 text-[13px] text-fg outline-none focus:border-accent'

export function Field({ label, children, hint }: { label: string; children: ReactNode; hint?: string }) {
  return (
    <label className="block text-[12px] text-fg2">
      <span className="mb-1 block">{label}</span>
      {children}
      {hint && <span className="mt-1 block text-[11.5px] text-muted">{hint}</span>}
    </label>
  )
}

/** Draggable divider.  `onDrag` receives the pointer delta in px since the drag started. */
export function useResize(onDrag: (delta: number) => void, axis: 'x' | 'y') {
  const start = useRef(0)
  return useCallback(
    (e: React.PointerEvent) => {
      e.preventDefault()
      start.current = axis === 'x' ? e.clientX : e.clientY
      const move = (ev: PointerEvent) => onDrag((axis === 'x' ? ev.clientX : ev.clientY) - start.current)
      const up = () => {
        window.removeEventListener('pointermove', move)
        window.removeEventListener('pointerup', up)
        document.body.style.cursor = ''
      }
      document.body.style.cursor = axis === 'x' ? 'col-resize' : 'row-resize'
      window.addEventListener('pointermove', move)
      window.addEventListener('pointerup', up)
    },
    [onDrag, axis],
  )
}

export function Divider({ axis, onDown }: { axis: 'x' | 'y'; onDown: (e: React.PointerEvent) => void }) {
  return (
    <div
      onPointerDown={onDown}
      role="separator"
      aria-orientation={axis === 'x' ? 'vertical' : 'horizontal'}
      className={clsx('group relative shrink-0 bg-transparent', axis === 'x' ? 'w-1.5 cursor-col-resize' : 'h-1.5 cursor-row-resize')}
    >
      <div className={clsx('absolute bg-border transition-colors group-hover:bg-accent', axis === 'x' ? 'left-[2px] top-0 h-full w-px' : 'left-0 top-[2px] h-px w-full')} />
    </div>
  )
}

export function Toasts({ items, onClose }: { items: { id: number; kind: string; text: string }[]; onClose: (id: number) => void }) {
  const color = (k: string) => (k === 'ok' ? '#42c98a' : k === 'err' ? '#f06a6a' : k === 'warn' ? '#f4b544' : '#5dadff')
  return (
    <div className="pointer-events-none fixed bottom-10 right-4 z-[200] flex w-[380px] flex-col gap-2" aria-live="polite">
      {items.map((t) => (
        <div key={t.id} className="toast-in pointer-events-auto flex items-start gap-2 rounded-lg border bg-elevated p-3 text-[13px] shadow-2xl" style={{ borderColor: `${color(t.kind)}88` }}>
          <span className="mt-1 h-2 w-2 shrink-0 rounded-full" style={{ background: color(t.kind) }} />
          <span className="selectable flex-1 whitespace-pre-wrap break-words">{t.text}</span>
          <button onClick={() => onClose(t.id)} className="text-muted hover:text-fg" aria-label="Закрити"><X size={14} /></button>
        </div>
      ))}
    </div>
  )
}
