import { api } from './api'
import { useApp } from '../store/app'
import { useSettings } from '../store/settings'

const sepOf = (p: string) => (p.includes('\\') ? '\\' : '/')
export const dirOf = (p: string) => p.replace(/[\\/][^\\/]*$/, '')
export const joinP = (dir: string, name: string) => dir.replace(/[\\/]+$/, '') + sepOf(dir) + name

export const P_NAME = 'lang_english_text_p.xpps'

/** Folders worth looking into for the `_p` original: where the main English file lies (the program's Оригінали, a game folder). */
export function hintDirs(): string[] {
  const st = useSettings.getState().s
  const project = useApp.getState().project
  return [st.quick.en, project?.enPath].filter(Boolean).map((m) => dirOf(m as string))
}

/** The game folder is the same one as for the main text file (quick build or the open project). */
export function mainGameDir(): string {
  const st = useSettings.getState().s
  return useApp.getState().project?.gamePath || st.quick.game || ''
}

/**
 * Where the clean `lang_english_text_p.xpps` is: the same places as the main text file.  In every folder the installer's
 * `.studio-backup` (the untouched original) comes before the file itself, because an earlier install replaced the file.
 * Order: the user's own choice, next to the main English file, the game folder, next to the program.
 */
export async function resolvePOriginal(): Promise<string | null> {
  const st = useSettings.getState().s
  const project = useApp.getState().project
  const cands: string[] = []
  const dirs = [st.quick.en, project?.enPath].filter(Boolean).map((m) => dirOf(m as string))
  const game = mainGameDir()
  if (game) dirs.push(game)
  for (const d of dirs) { cands.push(joinP(d, P_NAME + '.studio-backup')); cands.push(joinP(d, P_NAME)) }
  const defaults = await api.portableDefaults().catch(() => null)
  if (defaults?.enP) cands.push(defaults.enP)
  for (const c of cands) if (await api.exists(c).catch(() => false)) return c
  return null
}
