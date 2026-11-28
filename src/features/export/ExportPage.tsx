import { CheckCircle2, FolderOpen, Hammer, Search, XCircle } from 'lucide-react'
import { useEffect, useState } from 'react'
import { api, pickFile, pickFolder } from '../../lib/api'
import { resolvePOriginal } from '../../lib/pfile'
import { exportPTxt, exportTextDialog } from '../../lib/actions'
import type { BuildResult } from '../../lib/types'
import { useApp } from '../../store/app'
import { useSettings } from '../../store/settings'
import { Button, Field, Modal, inputCls, selectCls } from '../../components/ui'

const FONT_NAMES: Record<number, string> = { 0: '0 — основний (субтитри, меню)', 1: '1 — заголовки (капітель)', 6: '6 — заголовки (потертий)', 3: '3 — додатковий інтерфейс', 4: '4 — додатковий інтерфейс', 5: '5 — додатковий інтерфейс' }

export function ExportPage() {
  const app = useApp()
  const { s, set } = useSettings()
  const p = app.project
  const [game, setGame] = useState(p?.gamePath ?? '')
  const [busy, setBusy] = useState(false)
  const [log, setLog] = useState<string[]>([])
  const [res, setRes] = useState<BuildResult | null>(null)
  const [confirm, setConfirm] = useState(false)
  useEffect(() => { setGame(p?.gamePath ?? '') }, [p?.gamePath])
  const [found, setFound] = useState<string | undefined>(undefined)
  // lang_english_text_p.xpps (photo mode, stencil art ...) is built together with the main file when its translation TXT is set
  const [pTxt, setPTxt] = useState(p?.pTxtPath ?? '')
  const [pOrig, setPOrig] = useState<string | null | undefined>(undefined)
  const [resP, setResP] = useState<BuildResult | null>(null)
  const [errP, setErrP] = useState('')
  useEffect(() => { setPTxt(p?.pTxtPath ?? '') }, [p?.pTxtPath])
  useEffect(() => { void resolvePOriginal().then(setPOrig) }, [p?.dbPath, game, p?.enPath])
  const savePTxt = async (v: string) => { setPTxt(v); if (p) { await api.projectSetMeta('p_txt_path', v); app.setProject({ ...p, pTxtPath: v }) } }
  const saveGame = async (g: string) => { setGame(g); if (p) { await api.projectSetMeta('game_path', g); app.setProject({ ...p, gamePath: g }) } }
  // …/CUSAxxxxx/art/cache whose lang_english_text.xpps (or its .studio-backup) is the project's game
  const detect = async (force: boolean) => {
    if (!p) return
    try {
      const list = await api.gameDetect()
      const fit = list.filter((g) => g.matches)
      if (fit.length === 1) { await saveGame(fit[0].path); setFound(`Знайдено автоматично: ${fit[0].game || 'гра'} (${fit[0].cusa})`) }
      else if (fit.length > 1) setFound(`Знайдено кілька тек цієї гри: ${fit.map((g) => g.path).join('  ·  ')}`)
      else if (force) setFound(list.length ? `Знайдено інші ігри (${list.map((g) => g.cusa).join(', ')}), але не цей файл — вкажіть теку вручну.` : 'Теку гри не знайдено — вкажіть вручну.')
    } catch { /* detection is only a convenience */ }
  }
  useEffect(() => { if (p && !p.gamePath) void detect(false) }, [p?.dbPath])
  const run = async (install: boolean, confirmOverwrite = false) => {
    setBusy(true); setRes(null); setResP(null); setErrP(''); setLog([])
    try {
      const enPPath = await resolvePOriginal()
      const r = await api.build({ fonts: s.fonts, fontMode: s.fontMode, install, confirmOverwrite, enPPath, pTxtPath: pTxt || null })
      setRes(r); setResP(r.pResult ?? null); setErrP(r.pError ?? '')
      app.journal(r.report.ok ? 'ok' : 'err', `Збірка: ${r.report.ok ? 'успішно' : 'ПОМИЛКА'} ${r.outPath}`)
      if (r.report.ok) app.toast('ok', install ? `Збірку перевірено та встановлено:\n${r.installedTo}` : `Збірку перевірено:\n${r.outPath}`)
      else app.toast('err', 'Збірка не пройшла перевірки — у гру нічого не скопійовано.')
    } catch (e) {
      const m = (e as Error).message
      if (m.includes('потрібне підтвердження')) setConfirm(true)
      else { app.toast('err', m); app.journal('err', m) }
    } finally { setBusy(false) }
  }
  return (
    <div className="h-full overflow-auto p-6"><div className="mx-auto max-w-4xl space-y-4">
      <h1 className="text-[20px] font-bold">Експорт і установка</h1>
      {p && (!p.enOk || (!p.ruOk && !!p.ruPath)) && (
        <div className="flex items-center justify-between gap-3 rounded-md border border-warn/40 bg-warn/10 px-3 py-2 text-[12.5px] text-warn">
          <span>Оригінали не знайдено на цьому комп'ютері ({!p.enOk ? 'англійський' : ''}{!p.enOk && !p.ruOk ? ' і ' : ''}{!p.ruOk ? 'російський' : ''}). Для збірки вкажіть їх.</span>
          <Button size="sm" onClick={() => app.setRelinkOpen(true)}>Вказати файли…</Button>
        </div>
      )}

      <section className="rounded-xl border border-border bg-surface p-4">
        <h2 className="mb-2 text-[14px] font-semibold">Текст</h2>
        <p className="mb-3 text-[12.5px] text-fg2">Службові символи, переноси рядків і структура субтитрів зберігаються. UTF-8 без BOM, переноси LF.</p>
        <div className="flex gap-2"><Button onClick={() => exportTextDialog('txt')}>Експорт TXT</Button><Button onClick={() => exportTextDialog('json')}>Експорт JSON</Button><Button onClick={() => exportTextDialog('tsv')}>Експорт TSV</Button><Button onClick={exportPTxt}>Експорт _P → TXT</Button></div>
      </section>

      <section className="space-y-3 rounded-xl border border-border bg-surface p-4">
        <h2 className="text-[14px] font-semibold">Збірка lang_english_text.xpps</h2>
        {p && /_p\.xpps$/i.test(p.enPath) && <p className="rounded-md border border-border bg-bg p-2 text-[12.5px] text-fg2">Це lang_english_text_p.xpps (режим фото, трафарети): шрифтів у ньому немає, збирається лише текст. Шрифти з українською абеткою лежать в основному lang_english_text.xpps.</p>}
        <p className="text-[12.5px] text-fg2">Збираються шрифти з повною українською абеткою та пакується текст. Перед записом виконується повна перевірка: кожен байт оригіналу, усі вказівники, таблиці гліфів, структура блоків. Якщо щось не так — файл не створюється.</p>
        <div className="flex flex-wrap gap-x-5 gap-y-1.5">{[0, 1, 6, 3, 4, 5].map((f) => <label key={f} className="flex items-center gap-2 text-[13px]"><input type="checkbox" checked={s.fonts.includes(f)} onChange={(e) => set({ fonts: e.target.checked ? [...s.fonts, f] : s.fonts.filter((x) => x !== f) })} />Шрифт {FONT_NAMES[f]}</label>)}</div>
        <div className="flex items-center gap-3 text-[13px]"><span className="text-fg2">Режим атласу:</span><select className={selectCls} value={s.fontMode} onChange={(e) => set({ fontMode: e.target.value })}><option value="auto">auto (рекомендовано)</option><option value="expand">expand</option><option value="holes">holes</option></select></div>
        <Field label="Тека гри (art/cache — тека, де лежить lang_english_text.xpps)" hint={found}>
          <div className="flex gap-2"><input className={inputCls} value={game} onChange={(e) => setGame(e.target.value)} onBlur={() => saveGame(game)} placeholder="D:\Games\Infamous\…\CUSA00004\art\cache" /><Button onClick={async () => { const f = await pickFolder('Тека art/cache'); if (f) saveGame(f) }}><FolderOpen size={15} /></Button></div>
        </Field>
        <Field label="Інший TXT для _P (необов'язково)" hint={`${p && p.pSectionGroups > 0 ? `Секція _P зі спільного TXT збережена в проєкті (${p.pSectionGroups} груп) і збирається разом. ` : 'Секція _P у спільному TXT (після рядка-розділювача) збирається разом автоматично. '}${pOrig === undefined ? '' : pOrig ? `Оригінал _P: ${pOrig}` : 'lang_english_text_p.xpps поруч з основним англійським файлом чи в теці гри не знайдено.'}`}>
          <div className="flex gap-2"><input className={inputCls} value={pTxt} onChange={(e) => setPTxt(e.target.value)} onBlur={() => savePTxt(pTxt)} placeholder="EN_p_all_texts.txt з вашим перекладом" /><Button onClick={async () => { const f = await pickFile([{ name: 'TXT / CSV', extensions: ['txt', 'csv'] }], 'Переклад _P'); if (f) savePTxt(f) }}><FolderOpen size={15} /></Button></div>
        </Field>
        <div className="flex flex-wrap gap-2">
          <Button onClick={() => detect(true)}><Search size={15} /> Знайти теку гри автоматично</Button>
          <Button variant="secondary" loading={busy} onClick={() => run(false)}><Hammer size={15} /> Лише зібрати й перевірити</Button>
          <Button variant="primary" loading={busy} disabled={!game} onClick={() => setConfirm(true)}>Зібрати й встановити в гру…</Button>
        </div>
        <p className="text-[12px] text-muted">При першій заміні файл гри зберігається як <span className="font-mono">lang_english_text.xpps.studio-backup</span> поруч із ним. lang_english_text_p.xpps не змінюється ніколи. Працездатність у грі підтверджується лише вашим тестом.</p>
      </section>

      {(log.length > 0 || res || resP || errP) && (
        <section className="space-y-2 rounded-xl border border-border bg-surface p-4">
          <h2 className="text-[14px] font-semibold">Хід збірки</h2>
          <div className="selectable max-h-40 overflow-auto rounded-md bg-bg p-2 font-mono text-[12px] text-fg2">{log.map((l, i) => <div key={i}>{l}</div>)}</div>
          {res && (
            <div className="space-y-1 text-[13px]">
              <div className={`flex items-center gap-2 font-semibold ${res.report.ok ? 'text-ok' : 'text-err'}`}>{res.report.ok ? <CheckCircle2 size={18} /> : <XCircle size={18} />}{res.report.ok ? 'Усі перевірки пройдено' : 'Перевірки не пройдено'}</div>
              {res.report.checks.map((c, i) => <div key={i} className="selectable text-fg2">✓ {c}</div>)}
              {res.report.errors.map((c, i) => <div key={i} className="selectable text-err">✕ {c}</div>)}
              {res.report.warnings.map((c, i) => <div key={i} className="selectable text-warn">! {c}</div>)}
              <div className="selectable font-mono text-[12px] text-muted">SHA-256: {res.report.sha256Output} · {res.report.sizeOutput.toLocaleString('uk-UA')} байт</div>
              {res.extraInstalled?.map((c, i) => <div key={i} className="selectable text-[12px] text-ok">✓ {c}</div>)}
              <div className="selectable text-[12px] text-muted">Файл: {res.outPath}{res.installedTo ? ` → встановлено: ${res.installedTo}` : ''}{res.gameBackup ? ` · резервна копія: ${res.gameBackup}` : ''}</div>
            </div>)}
          {(resP || errP) && (
            <div className="space-y-1 border-t border-border pt-2 text-[13px]">
              {resP && <div className={`flex items-center gap-2 font-semibold ${resP.report.ok ? 'text-ok' : 'text-err'}`}>{resP.report.ok ? <CheckCircle2 size={18} /> : <XCircle size={18} />}_P (lang_english_text_p.xpps): {resP.report.ok ? (resP.installedTo ? 'зібрано й встановлено' : 'зібрано й перевірено') : 'ПОМИЛКА'}</div>}
              {resP?.report.errors.map((c, i) => <div key={i} className="selectable text-err">✕ {c}</div>)}
              {errP && <div className="selectable whitespace-pre-wrap text-err">✕ {errP}</div>}
              {resP?.extraInstalled?.map((c, i) => <div key={i} className="selectable text-[12px] text-ok">✓ {c}</div>)}
              {resP && <div className="selectable text-[12px] text-muted">Файл: {resP.outPath}{resP.installedTo ? ` → ${resP.installedTo}` : ''}{resP.gameBackup ? ` · резервна копія: ${resP.gameBackup}` : ''}</div>}
            </div>)}
        </section>)}

      <Modal open={confirm} onOpenChange={setConfirm} title="Замінити файл у теці гри?" footer={<><Button variant="ghost" onClick={() => setConfirm(false)}>Скасувати</Button><Button variant="primary" onClick={() => { setConfirm(false); run(true, true) }}>Зібрати й замінити</Button></>}>
        <p className="text-[13px] text-fg2">Файл <span className="selectable font-mono text-fg">{game}\lang_english_text.xpps</span> буде замінено. Якщо резервної копії ще немає, вона створюється автоматично. Закрийте гру перед установкою.</p>
      </Modal>
    </div></div>
  )
}
