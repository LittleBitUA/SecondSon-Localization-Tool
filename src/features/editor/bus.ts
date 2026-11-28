// Tiny event bus between panels and the segment editor (focus / insert text at cursor).
type Fn = (text?: string) => void
const subs: Record<string, Set<Fn>> = {}
export const bus = {
  on(ev: string, fn: Fn) { (subs[ev] ??= new Set()).add(fn); return () => { subs[ev].delete(fn) } },
  emit(ev: string, text?: string) { subs[ev]?.forEach((f) => f(text)) },
}
