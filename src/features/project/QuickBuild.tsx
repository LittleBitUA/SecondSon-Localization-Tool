import { CheckCircle2, FolderOpen, Search, XCircle } from 'lucide-react'
import { useEffect, useState } from 'react'
import { api, pickFile, pickFolder } from '../../lib/api'
import type { BuildResult } from '../../lib/types'
import { useSettings } from '../../store/settings'
import { Button, Field, Modal, inputCls } from '../../components/ui'
import { hintDirs, mainGameDir, resolvePOriginal } from '../../lib/pfile'

const P_MARK = '# ===== lang_english_text_p.xpps ====='

/** Translation TXT -> verified lang_english_text.xpps -> game folder.  No project, nothing else to set up. */
export function QuickBuildDialog({ open, onOpenChange, kind = 'main' }: { open: boolean; onOpenChange: (o: boolean) => void; kind?: 'main' | 'p' }) {
  const { s, set } = useSettings()
  const isP = kind === 'p'                      // lang_english_text_p.xpps: photo mode, stencil art ...  (text only, no fonts)
  const key = isP ? 'quickP' : 'quick'
  const q = s[key]
  const fileName = isP ? 'lang_english_text_p.xpps' : 'lang_english_text.xpps'
  const [busy, setBusy] = useState(false)
  const [log, setLog] = useState<string[]>([])
  const [res, setRes] = useState<BuildResult | null>(null)
  const [err, setErr] = useState('')
  const [ask, setAsk] = useState(false)
  const upd = (p: Partial<typeof q>) => set({ [key]: { ...q, ...p } } as never)
  // _P starts from the game folder of the main text file, but it can be another one (a patch folder next to it)
  const updGame = (g: string) => upd({ game: g })
  const [found, setFound] = useState<string | undefined>(undefined)
  // _P: Second Son and First Light have different `_p` files.  The TXT decides: it is tried against every clean `_p` found (next to
  // the program and in the games' folders) and the one it fits gives the original AND the game folder.
  const autoP = async () => {
    const cur = useSettings.getState().s.quickP
    if (!cur.txt) return
    try {
      const d = await api.pDetect(cur.txt, hintDirs())
      if (d.en) {
        useSettings.getState().set({ quickP: { ...cur, en: d.en, game: d.game ?? (cur.game || mainGameDir()) } })
        setFound(d.label ? `Визначено за TXT: ${d.label}` : 'Оригінал _P визначено за TXT; теку гри вкажіть вручну')
      } else setFound(d.message)
    } catch (e) { setFound((e as Error).message) }
  }
  useEffect(() => { if (open && isP) void autoP() }, [open, q.txt])
  // append the texts of lang_english_text_p.xpps to the user's TXT (the first time the old file is kept as .before_p.bak)
  const attachP = async () => {
    const f = await pickFile([{ name: 'TXT', extensions: ['txt'] }], 'TXT з перекладом _P (EN_p_all_texts.txt)')
    if (!f) return
    try { const n = await api.txtAttachP(q.txt, f); setErr(''); setLog((l) => [...l, `Додано секцію _P: ${n} груп → ${q.txt}`]) } catch (e) { setErr((e as Error).message) }
  }
  // find …/CUSAxxxxx/art/cache whose lang_english_text.xpps is the same game as the chosen English file
  const detect = async (force: boolean) => {
    try {
      const cur = useSettings.getState().s[key]
      if (!force && cur.game) return
      const list = await api.gameDetect(cur.en || undefined)
      const fit = list.filter((g) => g.matches)
      const pick = fit.length === 1 ? fit[0] : fit.length === 0 && list.length === 1 ? list[0] : undefined
      if (pick) { useSettings.getState().set({ [key]: { ...cur, game: pick.path } } as never); setFound(`Знайдено автоматично: ${pick.game || 'гра'} (${pick.cusa})`) }
      else if (list.length === 0) setFound(force ? 'Теку гри не знайдено — вкажіть вручну.' : undefined)
      else setFound(`Знайдено кілька тек (${list.map((g) => g.cusa).join(', ')}) — оберіть потрібну вручну або вкажіть відповідний англійський файл.`)
    } catch { /* detection is only a convenience */ }
  }
  useEffect(() => { if (open) void detect(false) }, [open, q.en])

  // portable package: pre-fill the files that lie next to the program (only fields that are still empty)
  useEffect(() => {
    if (!open) return
    api.portableDefaults().then((d) => {
      const cur = useSettings.getState().s[key]
      const next = { ...cur }
      if (!cur.en && (isP ? d.enP : d.en)) next.en = (isP ? d.enP : d.en)!
      if (!cur.ru && !isP && d.ru) next.ru = d.ru
      if (!cur.txt && (isP ? d.txtP : d.txt)) next.txt = (isP ? d.txtP : d.txt)!
      // the game folder starts as the one of the main text file (it can be changed: the patch files may lie in another folder)
      if (isP && !cur.game) { const g = mainGameDir(); if (g) next.game = g }
      if (JSON.stringify(next) !== JSON.stringify(cur)) useSettings.getState().set({ [key]: next } as never)
    }).catch(() => {})

  }, [open])

  useEffect(() => {
    let off: (() => void) | undefined
    api.onBuildProgress((m) => setLog((l) => [...l, m])).then((u) => { off = u })
    return () => off?.()
  }, [])

  const run = async (install: boolean, confirmOverwrite: boolean) => {
    setBusy(true); setErr(''); setRes(null); setLog([])
    try {
      // a `_p` section in the same TXT is built together; the TXT decides which game's `_p` original is meant
      const enPPath = isP ? null : ((await api.pDetect(q.txt, hintDirs()).catch(() => null))?.en ?? (await resolvePOriginal()))
      setRes(await api.quickBuild({ enPath: q.en, ruPath: q.ru, txtPath: q.txt, gameDir: q.game, fonts: s.fonts, install, confirmOverwrite, enPPath }))
    } catch (e) {
      const m = (e as Error).message
      if (m.includes('потрібне підтвердження')) setAsk(true)
      else setErr(m)
    } finally { setBusy(false) }
  }

  const row = (label: string, value: string, onChange: (v: string) => void, onPick: () => void, hint?: string) => (
    <Field label={label} hint={hint}>
      <div className="flex gap-2"><input className={inputCls} value={value} onChange={(e) => onChange(e.target.value)} /><Button onClick={onPick}><FolderOpen size={15} /></Button></div>
    </Field>
  )
  const ready = q.en && q.txt && (isP || q.ru || /_p\.xpps$/i.test(q.en))

  return (
    <Modal open={open} onOpenChange={onOpenChange} title={isP ? "Імпорт _P: TXT → lang_english_text_p.xpps → гра" : "Швидка збірка: TXT → гра"} width={720}
      footer={<><Button variant="ghost" onClick={() => onOpenChange(false)}>Закрити</Button>
        <Button loading={busy} disabled={!ready} onClick={() => run(false, false)}>Лише зібрати й перевірити</Button>
        <Button variant="primary" loading={busy} disabled={!ready || !q.game} onClick={() => run(true, false)}>Зібрати й встановити в гру</Button></>}>
      <div className="space-y-3">
        <p className="text-[12.5px] text-fg2">{isP ? 'Режим фото, трафарети та інші рядки патча. Шрифтів у цьому файлі немає: збирається лише текст, а літери беруться з основного lang_english_text.xpps (його теж треба встановити). Шляхи запам\'ятовуються окремо від основної збірки.' : 'Редагуйте текстовий файл як раніше, а тут — одна кнопка. Шрифти з повною кирилицею створюються автоматично під час збірки; шляхи запам\'ятовуються.'}</p>
        {row('Файл перекладу TXT або CSV', q.txt, (v) => upd({ txt: v }), async () => { const p = await pickFile([{ name: 'TXT / CSV', extensions: ['txt', 'csv'] }], 'Переклад TXT / CSV'); if (p) upd({ txt: p }) }, isP ? undefined : 'CSV First Light (id, offset, byte_length, sound_id, original, translation) теж підходить; для нього англійським файлом має бути lang_english_text.xpps від First Light.')}
        {row(`Англійський ${fileName} (чистий оригінал)`, q.en, (v) => upd({ en: v }), async () => { const p = await pickFile([{ name: 'XPPS', extensions: ['xpps'] }], 'EN XPPS'); if (p) upd({ en: p }) })}
        {!isP && row('Російський lang_russian_text.xpps (джерело форм літер)', q.ru, (v) => upd({ ru: v }), async () => { const p = await pickFile([{ name: 'XPPS', extensions: ['xpps'] }], 'RU XPPS'); if (p) upd({ ru: p }) }, 'Потрібен лише для шрифтів; не змінюється.')}
        {row('Тека гри (art\\cache)', q.game, (v) => updGame(v), async () => { const p = await pickFolder('Тека art/cache'); if (p) updGame(p) }, found)}
        <div className="flex flex-wrap gap-2">
          <Button size="sm" onClick={() => detect(true)}><Search size={14} /> Знайти теку гри автоматично</Button>
          {!isP && <Button size="sm" disabled={!q.txt} onClick={attachP}>Додати тексти _P до мого TXT…</Button>}
        </div>
        {!isP && <p className="text-[12px] text-muted">Один спільний TXT: після основних блоків іде рядок <span className="font-mono">{P_MARK}</span> і блоки _P у тому самому форматі. Така секція збирається разом з основним файлом тією ж кнопкою (і ставиться також у теку патча, якщо там є копія).</p>}
        {err && <div className="selectable whitespace-pre-wrap rounded-md border border-err/50 bg-err/10 p-3 text-[12.5px] text-err">{err}</div>}
        {(log.length > 0 || res) && (
          <div className="space-y-2">
            {log.length > 0 && <div className="selectable max-h-28 overflow-auto rounded-md bg-bg p-2 font-mono text-[12px] text-fg2">{log.map((l, i) => <div key={i}>{l}</div>)}</div>}
            {res && (
              <div className="space-y-1 text-[13px]">
                <div className={`flex items-center gap-2 font-semibold ${res.report.ok ? 'text-ok' : 'text-err'}`}>{res.report.ok ? <CheckCircle2 size={18} /> : <XCircle size={18} />}{res.report.ok ? (res.installedTo ? 'Перевірено й встановлено в гру' : 'Усі перевірки пройдено') : 'Перевірки не пройдено — нічого не записано'}</div>
                {res.report.errors.map((c, i) => <div key={i} className="selectable text-err">✕ {c}</div>)}
                <div className="selectable text-[12px] text-muted">Файл: {res.outPath}{res.installedTo ? ` → ${res.installedTo}` : ''}{res.gameBackup ? ` · резервна копія: ${res.gameBackup}` : ''}</div>
                {res.extraInstalled?.map((c, i) => <div key={i} className="selectable text-[12px] text-ok">✓ {c}</div>)}
                <div className="selectable font-mono text-[11.5px] text-muted">SHA-256: {res.report.sha256Output}</div>
                {(res.pResult || res.pError) && (
                  <div className="mt-2 space-y-1 border-t border-border pt-2">
                    {res.pResult && <div className={`flex items-center gap-2 font-semibold ${res.pResult.report.ok ? 'text-ok' : 'text-err'}`}>{res.pResult.report.ok ? <CheckCircle2 size={18} /> : <XCircle size={18} />}_P (lang_english_text_p.xpps) зі спільного TXT: {res.pResult.report.ok ? (res.pResult.installedTo ? 'зібрано й встановлено' : 'зібрано й перевірено') : 'ПОМИЛКА'}</div>}
                    {res.pResult?.report.errors.map((c, i) => <div key={i} className="selectable text-err">✕ {c}</div>)}
                    {res.pError && <div className="selectable whitespace-pre-wrap text-err">✕ {res.pError}</div>}
                    {res.pResult?.extraInstalled?.map((c, i) => <div key={i} className="selectable text-[12px] text-ok">✓ {c}</div>)}
                    {res.pResult && <div className="selectable text-[12px] text-muted">Файл: {res.pResult.outPath}{res.pResult.installedTo ? ` → ${res.pResult.installedTo}` : ''}{res.pResult.gameBackup ? ` · резервна копія: ${res.pResult.gameBackup}` : ''}</div>}
                  </div>)}
              </div>)}
          </div>)}
      </div>
      <Modal open={ask} onOpenChange={setAsk} title="Замінити файл у теці гри?" width={480}
        footer={<><Button variant="ghost" onClick={() => setAsk(false)}>Скасувати</Button><Button variant="primary" onClick={() => { setAsk(false); run(true, true) }}>Замінити</Button></>}>
        <p className="text-[13px] text-fg2">У теці гри вже є <span className="font-mono text-fg">{fileName}</span>. Він буде замінений (так само копії в сусідніх теках патча, напр. CUSA00004-patch, якщо там є такий файл); якщо резервної копії ще немає, перший файл зберігається як <span className="font-mono">.studio-backup</span>. Закрийте гру перед установкою.</p>
      </Modal>
    </Modal>
  )
}
