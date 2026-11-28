import { FolderOpen } from 'lucide-react'
import { useEffect, useState } from 'react'
import { api, pickFolder } from '../../lib/api'
import type { LangFile, LangResult } from '../../lib/types'
import { useApp } from '../../store/app'
import { Button, Field, Modal, inputCls } from '../../components/ui'

const NAMES: Record<string, string> = {
  turkish: 'турецька', swedish: 'шведська', portuguese: 'португальська', polish: 'польська', norwegian: 'норвезька', italian: 'італійська',
  russian: 'російська', french: 'французька', german: 'німецька', spanish: 'іспанська', danish: 'данська', dutch: 'нідерландська',
  finnish: 'фінська', japanese: 'японська', korean: 'корейська', czech: 'чеська', greek: 'грецька', hungarian: 'угорська',
  arabic: 'арабська', chinese: 'китайська', latam: 'іспанська (Лат. Америка)',
}

/** Writes the game's other language files as reference TXT (same numbering as the project) — for comparing translations. */
export function LangsDialog() {
  const open = useApp((s) => s.langsOpen)
  const setOpen = useApp((s) => s.setLangsOpen)
  const project = useApp((s) => s.project)
  const journal = useApp((s) => s.journal)
  const [dir, setDir] = useState('')
  const [out, setOut] = useState('')
  const [files, setFiles] = useState<LangFile[]>([])
  const [sel, setSel] = useState<Set<string>>(new Set())
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')
  const [res, setRes] = useState<LangResult[] | null>(null)

  const scan = async (d: string) => {
    setErr(''); setRes(null)
    if (!d) { setFiles([]); return }
    try {
      const f = await api.langsScan(d)
      setFiles(f)
      setSel(new Set(f.map((x) => x.code)))
      if (f.length === 0) setErr('У цій теці немає файлів lang_<мова>_text.xpps.')
    } catch (e) { setFiles([]); setErr((e as Error).message) }
  }

  useEffect(() => {
    if (!open || !project) return
    setRes(null)
    api.langsDefaultOut().then(setOut).catch(() => setOut(''))
    const d = project.gameOk ? project.gamePath : ''
    setDir(d)
    void scan(d)
  }, [open, project?.dbPath]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!project) return null
  const toggle = (c: string) => setSel((s) => { const n = new Set(s); if (n.has(c)) n.delete(c); else n.add(c); return n })
  const run = async () => {
    setBusy(true); setErr(''); setRes(null)
    try {
      const r = await api.langsExport(dir, out, [...sel])
      setRes(r)
      journal('ok', `Розпаковано мови для звірки: ${r.filter((x) => !x.error).length} з ${r.length} → ${out}`)
    } catch (e) { setErr((e as Error).message) } finally { setBusy(false) }
  }
  return (
    <Modal open={open} onOpenChange={setOpen} title="Розпакувати інші мови гри" width={720}
      footer={<><Button variant="ghost" onClick={() => setOpen(false)}>Закрити</Button><Button variant="primary" loading={busy} disabled={sel.size === 0 || !out} onClick={run}>Розпакувати ({sel.size})</Button></>}>
      <div className="space-y-3">
        <p className="text-[12.5px] text-fg2">Файли мов гри лише читаються — у грі нічого не змінюється. Для кожної мови створюється TXT з тією ж нумерацією й заголовками, що й ваш файл перекладу, тож їх можна відкрити поруч. Такі файли не призначені для імпорту.</p>
        <Field label="Тека гри (art\cache), де лежать lang_*_text.xpps">
          <div className="flex items-center gap-2">
            <input className={inputCls} value={dir} onChange={(e) => setDir(e.target.value)} onBlur={() => scan(dir)} placeholder="D:\Games\…\art\cache" />
            <Button onClick={async () => { const p = await pickFolder('Тека art/cache'); if (p) { setDir(p); void scan(p) } }}><FolderOpen size={15} /></Button>
          </div>
        </Field>
        {files.length > 0 && (
          <div>
            <div className="mb-1 flex items-center justify-between text-[12px] text-fg2">
              <span>Знайдено мов: {files.length}</span>
              <span className="flex gap-3"><button className="hover:text-fg" onClick={() => setSel(new Set(files.map((f) => f.code)))}>усі</button><button className="hover:text-fg" onClick={() => setSel(new Set())}>жодної</button></span>
            </div>
            <div className="grid grid-cols-3 gap-1.5">
              {files.map((f) => (
                <label key={f.code} className="flex cursor-pointer items-center gap-2 rounded-md border border-border px-2.5 py-1.5 text-[13px] hover:bg-elevated">
                  <input type="checkbox" checked={sel.has(f.code)} onChange={() => toggle(f.code)} />
                  <span>{NAMES[f.code] ?? f.code}</span><span className="ml-auto font-mono text-[11px] text-muted">{f.code}</span>
                </label>
              ))}
            </div>
          </div>
        )}
        <Field label="Куди зберегти" hint="За замовчуванням — тека «Мови» поруч із файлом проєкту. Імена файлів: ref_<мова>.txt.">
          <div className="flex items-center gap-2">
            <input className={inputCls} value={out} onChange={(e) => setOut(e.target.value)} />
            <Button onClick={async () => { const p = await pickFolder('Куди зберегти'); if (p) setOut(p) }}><FolderOpen size={15} /></Button>
          </div>
        </Field>
        {err && <div className="selectable whitespace-pre-wrap rounded-md border border-err/50 bg-err/10 p-3 text-[12.5px] text-err">{err}</div>}
        {res && (
          <div className="selectable max-h-56 overflow-auto rounded-md border border-border bg-bg p-3 text-[12.5px]">
            {res.map((r) => (
              <div key={r.code} className={r.error ? 'text-err' : 'text-fg2'}>
                <b className="text-fg">{NAMES[r.code] ?? r.code}</b>{' — '}
                {r.error ? `не вдалося: ${r.error}` : `${r.matched} записів збігається з вашим файлом за ідентифікатором, ${r.missing} немає в цій мові → ${r.outPath}`}
              </div>
            ))}
          </div>
        )}
      </div>
    </Modal>
  )
}
