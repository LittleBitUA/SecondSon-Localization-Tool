import { Check, CircleDashed, Eye, HelpCircle, Pencil, PenLine, Sparkles } from 'lucide-react'
import { statusDef } from '../../lib/status'

const ICONS: Record<number, typeof Check> = { 0: CircleDashed, 1: Pencil, 2: PenLine, 3: Eye, 4: Sparkles, 5: Check, 6: HelpCircle }

export function StatusDot({ status, size = 16 }: { status: number; size?: number }) {
  const d = statusDef(status)
  const Icon = ICONS[status] ?? CircleDashed
  return (
    <span title={d.label} className="inline-flex items-center justify-center rounded" style={{ width: size + 6, height: size + 6, color: status === 0 ? d.color : '#0b0d10', background: status === 0 ? 'transparent' : d.color, border: status === 0 ? `1.5px solid ${d.color}` : 'none' }}>
      <Icon size={size - 4} strokeWidth={3} />
    </span>
  )
}

export function StatusLabel({ status }: { status: number }) {
  const d = statusDef(status)
  return <span className="inline-flex items-center gap-1.5 text-[12px]" style={{ color: d.color }}><StatusDot status={status} size={14} />{d.short}</span>
}
