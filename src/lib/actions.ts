import { api, pickFile, pickSave } from './api'
import { useApp } from '../store/app'
import { useSettings } from '../store/settings'
import { resolvePOriginal } from './pfile'

const app = () => useApp.getState()

export function rememberRecent(path: string) {
  const s = useSettings.getState()
  s.set({ recent: [path, ...s.s.recent.filter((p) => p !== path)].slice(0, 8) })
}

export async function openProjectFromPath(path: string) {
  try {
    const info = await api.projectOpen(path)
    app().setProject(info)
    rememberRecent(path)
    if (!info.enOk || !info.ruOk) app().setRelinkOpen(true)
    app().journal('ok', `Відкрито проєкт «${info.name}» (${info.total} сегментів)`)
    app().refreshStats()
    const last = useSettings.getState().s.lastPage
    app().setPage(last === 'overview' || !last ? 'editor' : (last as never))
  } catch (e) {
    app().toast('err', (e as Error).message)
  }
}

export async function openProjectDialog() {
  const p = await pickFile([{ name: 'Проєкт SecondSon Studio', extensions: ['ssproj'] }], 'Відкрити проєкт')
  if (p) await openProjectFromPath(p)
}

export async function importTextDialog(kind: 'txt' | 'json' | 'tsv' | 'csv') {
  const p = await pickFile([{ name: kind.toUpperCase(), extensions: [kind] }], kind === 'csv' ? 'Імпорт CSV (id, offset, byte_length, sound_id, original, translation)' : `Імпорт ${kind.toUpperCase()}`)
  if (!p) return
  try {
    const r = await api.textImport(kind, p)
    if (r.errors.length) {
      app().toast('err', `Імпорт скасовано — ${r.errors.length} помилок:\n${r.errors.slice(0, 6).join('\n')}`)
      app().journal('err', `Імпорт ${kind.toUpperCase()} відхилено: ${r.errors.length} помилок`)
      return
    }
    app().bump()
    app().refreshStats()
    app().journal('ok', `Імпорт ${kind.toUpperCase()}: оновлено ${r.changedGroups} сегментів, без змін ${r.unchanged}, пакет №${r.batch}`)
    const head = r.changedGroups > 0
      ? `Імпортовано: оновлено ${r.changedGroups} сегментів, без змін ${r.unchanged}.`
      : `Нічого не змінено: усі ${r.unchanged} рядків у файлі збігаються з проєктом (або з англійським оригіналом — повернення до оригіналу імпорт не робить).`
    app().toast(r.warnings.length ? 'warn' : 'ok', `${head}${r.warnings.length ? `\n${r.warnings.slice(0, kind === 'csv' ? 6 : 3).join('\n')}` : ''}${r.changedGroups > 0 ? `\nЗміни можна скасувати в «Історії змін» (пакет ${r.batch}).` : ''}`)
  } catch (e) {
    app().toast('err', (e as Error).message)
  }
}

export async function exportTextDialog(kind: 'txt' | 'json' | 'tsv') {
  const name = app().project?.name.replace(/[^\w\-]+/g, '_') ?? 'translation'
  const p = await pickSave(`${name}.${kind}`, [{ name: kind.toUpperCase(), extensions: [kind] }])
  if (!p) return
  try {
    const n = await api.textExport(kind, p)
    app().journal('ok', `Експорт ${kind.toUpperCase()}: ${n} записів → ${p}`)
    app().toast('ok', `Експортовано ${n} записів:\n${p}`)
  } catch (e) {
    app().toast('err', (e as Error).message)
  }
}

export async function backupNow() {
  try {
    const keep = useSettings.getState().s.backupKeep
    const p = await api.backupNow(keep)
    app().journal('ok', `Резервну копію збережено: ${p}`)
    return p
  } catch (e) {
    app().toast('err', (e as Error).message)
    return null
  }
}

/** Any lang_*.xpps (also lang_english_text_p.xpps) -> the editable TXT, without a project. */
export async function extractTxtFromXpps() {
  const src = await pickFile([{ name: 'XPPS', extensions: ['xpps'] }], 'Який XPPS перетворити на TXT (наприклад lang_english_text_p.xpps)')
  if (!src) return
  const base = (src.split(/[\\/]/).pop() ?? 'texts').replace(/\.xpps$/i, '')
  const out = await pickSave(`${base}.txt`, [{ name: 'TXT', extensions: ['txt'] }])
  if (!out) return
  try {
    const n = await api.xppsToTxt(src, out)
    app().journal('ok', `TXT з XPPS: ${n} груп → ${out}`)
    app().toast('ok', `Готово: ${n} груп у файлі\n${out}`)
  } catch (e) {
    app().toast('err', (e as Error).message)
  }
}

/** lang_english_text_p.xpps (photo mode, stencil art ...) -> the editable TXT.  The clean file is looked for where the main text
 *  file lies and in the same game folder (the installer's .studio-backup first); otherwise the user picks it. */
export async function exportPTxt() {
  let src = await resolvePOriginal()
  if (!src) src = await pickFile([{ name: 'XPPS', extensions: ['xpps'] }], 'Вкажіть lang_english_text_p.xpps')
  if (!src) return
  const out = await pickSave('EN_p_all_texts.txt', [{ name: 'TXT', extensions: ['txt'] }])
  if (!out) return
  try {
    const n = await api.xppsToTxt(src, out)
    app().journal('ok', `Експорт _P: ${n} груп з ${src} → ${out}`)
    app().toast('ok', `Експорт _P: ${n} груп\n${out}\nДжерело: ${src}`)
  } catch (e) {
    app().toast('err', (e as Error).message)
  }
}
