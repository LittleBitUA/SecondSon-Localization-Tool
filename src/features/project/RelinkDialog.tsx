import { CheckCircle2, FolderOpen, XCircle } from 'lucide-react'
import { useEffect, useState } from 'react'
import { api, pickFile, pickFolder } from '../../lib/api'
import { useApp } from '../../store/app'
import { Button, Field, Modal, inputCls } from '../../components/ui'

/** Files of a project are paths on ONE computer.  When a project comes from somebody else (or the folders moved),
 *  this dialog points it at the files on this computer; the English file is verified against the project. */
export function RelinkDialog() {
  const open = useApp((s) => s.relinkOpen)
  const setOpen = useApp((s) => s.setRelinkOpen)
  const project = useApp((s) => s.project)
  const patch = useApp((s) => s.patchProject)
  const toast = useApp((s) => s.toast)
  const journal = useApp((s) => s.journal)
  const [en, setEn] = useState('')
  const [ru, setRu] = useState('')
  const [game, setGame] = useState('')
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')

  useEffect(() => {
    if (!open || !project) return
    setEn(project.enOk ? project.enPath : '')
    setRu(project.ruOk ? project.ruPath : '')
    setGame(project.gameOk ? project.gamePath : '')
    setErr('')
  }, [open, project?.dbPath]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!project) return null
  const Mark = ({ ok }: { ok: boolean }) => (ok ? <CheckCircle2 size={15} className="text-ok" /> : <XCircle size={15} className="text-err" />)
  const save = async () => {
    setBusy(true); setErr('')
    try {
      const info = await api.projectRelink({
        enPath: en && en !== project.enPath ? en : null,
        ruPath: ru && ru !== project.ruPath ? ru : null,
        gamePath: game !== project.gamePath ? game : null,
      })
      patch(info)
      journal('ok', 'Файли проєкту вказано на цьому комп\'ютері')
      toast('ok', 'Файли проєкту збережено')
      if (info.enOk) setOpen(false)
    } catch (e) { setErr((e as Error).message) } finally { setBusy(false) }
  }
  const row = (label: string, value: string, set: (v: string) => void, ok: boolean, onPick: () => void, hint: string) => (
    <Field label={label} hint={hint}>
      <div className="flex items-center gap-2"><Mark ok={ok} /><input className={inputCls} value={value} onChange={(e) => set(e.target.value)} placeholder="шлях на цьому комп'ютері" /><Button onClick={onPick}><FolderOpen size={15} /></Button></div>
    </Field>
  )
  return (
    <Modal open={open} onOpenChange={setOpen} title="Файли проєкту" width={700}
      footer={<><Button variant="ghost" onClick={() => setOpen(false)}>Пізніше</Button><Button variant="primary" loading={busy} onClick={save}>Зберегти</Button></>}>
      <div className="space-y-3">
        <p className="text-[12.5px] text-fg2">Проєкт запам'ятовує, де лежать оригінали на комп'ютері автора. Якщо він з іншого комп'ютера, вкажіть тут ті самі файли у себе. Переклад і редактор працюють і без них; файли потрібні для збірки й перегляду шрифтів.</p>
        {row('Англійський lang_english_text.xpps (чистий оригінал)', en, setEn, project.enOk, async () => { const p = await pickFile([{ name: 'XPPS', extensions: ['xpps'] }], 'Англійський XPPS'); if (p) setEn(p) }, 'Перевіряється: це має бути той самий файл, з якого створено проєкт.')}
        {row('Російський lang_russian_text.xpps (джерело форм літер)', ru, setRu, project.ruOk, async () => { const p = await pickFile([{ name: 'XPPS', extensions: ['xpps'] }], 'Російський XPPS'); if (p) setRu(p) }, 'Потрібен лише для шрифтів.')}
        {row('Тека гри (art\\cache), необов\'язково', game, setGame, project.gameOk, async () => { const p = await pickFolder('Тека art/cache'); if (p) setGame(p) }, 'Куди встановлювати готовий lang_english_text.xpps.')}
        {err && <div className="selectable whitespace-pre-wrap rounded-md border border-err/50 bg-err/10 p-3 text-[12.5px] text-err">{err}</div>}
      </div>
    </Modal>
  )
}
