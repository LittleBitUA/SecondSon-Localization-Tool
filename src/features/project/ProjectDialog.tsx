import { useEffect, useState } from 'react'
import { api, pickFile, pickSave } from '../../lib/api'
import { rememberRecent } from '../../lib/actions'
import { useApp } from '../../store/app'
import { Button, Field, Modal, inputCls } from '../../components/ui'
import { FolderOpen } from 'lucide-react'

export function ProjectDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const app = useApp()
  const [en, setEn] = useState('')
  const [ru, setRu] = useState('')
  const [txt, setTxt] = useState('')
  const [db, setDb] = useState('')
  const [dict, setDict] = useState('')
  const [name, setName] = useState('inFAMOUS: Second Son (UA)')
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')

  useEffect(() => {
    if (!open) return
    api.portableDefaults().then((d) => { if (d.en) setEn((v) => v || d.en!); if (d.ru) setRu((v) => v || d.ru!); if (d.txt) setTxt((v) => v || d.txt!); if (d.dict) setDict((v) => v || d.dict!) }).catch(() => {})
  }, [open])

  const pick = (set: (s: string) => void, ext: string[], label: string) => async () => { const p = await pickFile([{ name: label, extensions: ext }], label); if (p) set(p) }
  const create = async () => {
    setBusy(true); setErr('')
    try {
      const info = await api.projectCreate({ enPath: en, ruPath: ru, dbPath: db, txtPath: txt || null, name })
      app.setProject(info)
      rememberRecent(db)
      app.journal('ok', `Створено проєкт «${info.name}»: ${info.total} сегментів`)
      if (dict) {
        try { const [a, sk] = await api.glossaryImport(dict); app.journal('ok', `Словник: додано ${a} термінів, пропущено дублікатів ${sk}`); app.toast('ok', `Словник імпортовано: ${a} термінів`) } catch (e) { app.toast('warn', `Проєкт створено, але словник не імпортовано: ${(e as Error).message}`) }
      }
      app.refreshStats()
      app.setPage('editor')
      onOpenChange(false)
    } catch (e) { setErr((e as Error).message) } finally { setBusy(false) }
  }
  const row = (label: string, value: string, set: (s: string) => void, onPick: () => void, hint?: string) => (
    <Field label={label} hint={hint}>
      <div className="flex gap-2"><input className={inputCls} value={value} onChange={(e) => set(e.target.value)} /><Button onClick={onPick}><FolderOpen size={15} /></Button></div>
    </Field>
  )
  return (
    <Modal open={open} onOpenChange={onOpenChange} title="Новий проєкт" width={640}
      footer={<><Button variant="ghost" onClick={() => onOpenChange(false)}>Скасувати</Button><Button variant="primary" loading={busy} disabled={!en || !db || (!ru && !/_p\.xpps$/i.test(en))} onClick={create}>Створити проєкт</Button></>}>
      <div className="space-y-3">
        <Field label="Назва проєкту"><input className={inputCls} value={name} onChange={(e) => setName(e.target.value)} /></Field>
        {row('Англійський lang_english_text.xpps (чистий оригінал)', en, setEn, pick(setEn, ['xpps'], 'XPPS'), 'Файл ніколи не змінюється; результат збирається окремо.')}
        {row('Російський lang_russian_text.xpps (джерело гліфів)', ru, setRu, pick(setRu, ['xpps'], 'XPPS'), 'Для lang_english_text_p.xpps (режим фото, трафарети) не потрібен: у ньому немає шрифтів, збирається лише текст.')}
        {row('Готовий переклад TXT або CSV (необов\'язково)', txt, setTxt, pick(setTxt, ['txt', 'csv'], 'TXT / CSV'), 'TXT у форматі «### N — тип · ID · xK · оригінал» або CSV з колонками id, offset, byte_length, sound_id, original, translation (First Light): рядки зіставляються за ключем і текстом. Імпорт перевіряється перед записом.')}
        {row('Словник термінів (необов\'язково): Second Son.zip, CSV, XLSX', dict, setDict, pick(setDict, ['zip', 'html', 'csv', 'tsv', 'xlsx'], 'Словник'), 'Терміни зі статусом «Рекомендовано» перевіряються в QA; «Потрібна перевірка» — лише підказки.')}
        <Field label="Файл проєкту (.ssproj)" hint="База SQLite: переклад, історія, глосарій, пам'ять перекладів.">
          <div className="flex gap-2"><input className={inputCls} value={db} onChange={(e) => setDb(e.target.value)} /><Button onClick={async () => { const p = await pickSave('SecondSon.ssproj', [{ name: 'Проєкт', extensions: ['ssproj'] }]); if (p) setDb(p.endsWith('.ssproj') ? p : p + '.ssproj') }}><FolderOpen size={15} /></Button></div>
        </Field>
        {err && <div className="selectable rounded-md border border-err/50 bg-err/10 p-3 text-[12.5px] text-err">{err}</div>}
      </div>
    </Modal>
  )
}
