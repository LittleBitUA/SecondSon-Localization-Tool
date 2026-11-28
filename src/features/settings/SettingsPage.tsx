import { useState } from 'react'
import { api, pickFile, pickSave } from '../../lib/api'
import { comboOf, validateCombo } from '../../lib/hotkeys'
import { useApp } from '../../store/app'
import { DEFAULT_HOTKEYS, HOTKEY_LABELS, useSettings } from '../../store/settings'
import { Button, Field, Switch, inputCls, selectCls } from '../../components/ui'

const Section = ({ title, children }: { title: string; children: React.ReactNode }) => <section className="space-y-3 rounded-xl border border-border bg-surface p-4"><h2 className="text-[14px] font-semibold">{title}</h2>{children}</section>
const Row = ({ label, children, hint }: { label: string; children: React.ReactNode; hint?: string }) => <div className="flex items-center justify-between gap-4"><div><div className="text-[13px]">{label}</div>{hint && <div className="text-[11.5px] text-muted">{hint}</div>}</div>{children}</div>

export function SettingsPage() {
  const { s, set, resetLayout, exportJson, importJson } = useSettings()
  const app = useApp()
  const [rec, setRec] = useState<string | null>(null)
  const [err, setErr] = useState('')
  const [suffix, setSuffix] = useState('')
  const [who, setWho] = useState('')
  const record = (action: string) => (e: React.KeyboardEvent) => {
    e.preventDefault()
    if (e.key === 'Escape') { setRec(null); setErr(''); return }
    const c = comboOf(e)
    if (!c || ['Ctrl', 'Alt', 'Shift', 'Ctrl+Alt', 'Ctrl+Shift', 'Alt+Shift'].includes(c)) return
    const bad = validateCombo(c, s.hotkeys, action)
    if (bad) { setErr(bad); return }
    set({ hotkeys: { ...s.hotkeys, [action]: c } }); setRec(null); setErr('')
  }
  return (
    <div className="h-full overflow-auto p-6"><div className="mx-auto max-w-4xl space-y-4">
      <h1 className="text-[20px] font-bold">Налаштування</h1>
      <Section title="Вигляд">
        <Row label="Масштаб інтерфейсу"><div className="flex items-center gap-3"><input type="range" min={0.85} max={1.4} step={0.05} value={s.uiScale} onChange={(e) => set({ uiScale: Number(e.target.value) })} aria-label="Масштаб інтерфейсу" /><span className="w-12 text-right text-[13px]">{Math.round(s.uiScale * 100)}%</span></div></Row>
        <Row label="Розмір шрифту редактора"><div className="flex items-center gap-3"><input type="range" min={12} max={24} step={1} value={s.editorFontSize} onChange={(e) => set({ editorFontSize: Number(e.target.value) })} aria-label="Розмір шрифту" /><span className="w-12 text-right text-[13px]">{s.editorFontSize} px</span></div></Row>
        <Row label="Шрифт редактора"><select className={selectCls} value={s.editorFontFamily} onChange={(e) => set({ editorFontFamily: e.target.value })}><option value="system">Системний (Segoe UI)</option><option value="mono">Моноширинний</option></select></Row>
        <Row label="Декоративні ефекти (дим, світіння)" hint="Вимкніть для максимальної продуктивності"><Switch checked={s.fx} onChange={(v) => set({ fx: v })} label="Ефекти" /></Row>
        <Row label="Анімації"><Switch checked={s.anim} onChange={(v) => set({ anim: v })} label="Анімації" /></Row>
        <Row label="Розташування панелей"><Button onClick={() => { resetLayout(); app.toast('ok', 'Розташування панелей скинуто') }}>Скинути</Button></Row>
      </Section>
      <Section title="Редактор">
        <Row label="Показувати службові символи (↵)"><Switch checked={s.showWhitespace} onChange={(v) => set({ showWhitespace: v })} label="Службові символи" /></Row>
        <Row label="Службові коди як ⟦F003⟧ у полі перекладу" hint="Приватні символи гри (стиль, піктограми кнопок) стають видимими й редагованими; при збереженні повертаються до оригінальної форми."><Switch checked={s.tagDisplay} onChange={(v) => set({ tagDisplay: v })} label="Показ кодів" /></Row>
        <Row label="Автозбереження" hint="Зміни записуються в базу проєкту (транзакційно) через вказаний час після останнього символу."><Switch checked={s.autosave} onChange={(v) => set({ autosave: v })} label="Автозбереження" /></Row>
        <Row label="Затримка автозбереження, мс"><input type="number" className={inputCls + ' w-28'} min={200} max={10000} step={100} value={s.autosaveMs} onChange={(e) => set({ autosaveMs: Math.max(200, Number(e.target.value) || 700) })} /></Row>
        <Row label="Резервні копії: кожні N хвилин (0 — вимкнено)"><input type="number" className={inputCls + ' w-28'} min={0} max={240} value={s.backupMinutes} onChange={(e) => set({ backupMinutes: Math.max(0, Number(e.target.value) || 0) })} /></Row>
        <Row label="Скільки копій зберігати"><input type="number" className={inputCls + ' w-28'} min={1} max={200} value={s.backupKeep} onChange={(e) => set({ backupKeep: Math.max(1, Number(e.target.value) || 20) })} /></Row>
      </Section>
      <Section title="Хто говорить (за суфіксом ID)">
        <p className="text-[12px] text-muted">У файлі гри немає списку персонажів. ID реплік закінчуються суфіксом (наприклад «…_hro»). Якщо ви знаєте, що він означає, вкажіть це тут — програма покаже підказку в редакторі. Нічого не вгадується автоматично.</p>
        <div className="flex gap-2"><input className={inputCls + ' w-40'} placeholder="суфікс, напр. hro" value={suffix} onChange={(e) => setSuffix(e.target.value)} /><input className={inputCls} placeholder="персонаж" value={who} onChange={(e) => setWho(e.target.value)} /><Button onClick={() => { if (suffix && who) { set({ speakerSuffixes: { ...s.speakerSuffixes, [suffix]: who } }); setSuffix(''); setWho('') } }}>Додати</Button></div>
        <div className="flex flex-wrap gap-2">{Object.entries(s.speakerSuffixes).map(([k, v]) => <span key={k} className="flex items-center gap-2 rounded-md border border-border bg-elevated px-2 py-1 text-[12.5px]"><span className="font-mono">{k}</span> → {v}<button className="text-muted hover:text-err" aria-label="Видалити" onClick={() => { const n = { ...s.speakerSuffixes }; delete n[k]; set({ speakerSuffixes: n }) }}>×</button></span>)}</div>
      </Section>
      <Section title="Гарячі клавіші">
        <p className="text-[12px] text-muted">Клацніть комбінацію й натисніть нову. Системні та типові текстові (Ctrl+C/V/X/A…) зарезервовані. Скасування/повторення всередині поля перекладу виконує сам текстовий редактор.</p>
        <div className="grid grid-cols-2 gap-x-6 gap-y-1.5">
          {Object.keys(DEFAULT_HOTKEYS).map((a) => (
            <div key={a} className="flex items-center justify-between text-[13px]"><span>{HOTKEY_LABELS[a]}</span>
              <button onClick={() => { setRec(a); setErr('') }} onKeyDown={rec === a ? record(a) : undefined} onBlur={() => rec === a && setRec(null)} className={`kbd min-w-[120px] py-1 text-center ${rec === a ? '!border-accent !text-accent' : ''}`}>{rec === a ? 'натисніть…' : s.hotkeys[a]}</button></div>))}
        </div>
        {err && <div className="text-[12.5px] text-err">{err}</div>}
        <Button size="sm" onClick={() => set({ hotkeys: { ...DEFAULT_HOTKEYS } })}>Скинути до типових</Button>
      </Section>
      <Section title="Перенесення налаштувань">
        <div className="flex gap-2">
          <Button onClick={async () => { const p = await pickSave('secondson-settings.json', [{ name: 'JSON', extensions: ['json'] }]); if (p) { await api.writeText(p, exportJson()); app.toast('ok', 'Налаштування експортовано') } }}>Експорт налаштувань</Button>
          <Button onClick={async () => { const p = await pickFile([{ name: 'JSON', extensions: ['json'] }]); if (p) { try { importJson(await api.readText(p)); app.toast('ok', 'Налаштування імпортовано') } catch (e) { app.toast('err', `Файл налаштувань пошкоджений: ${(e as Error).message}`) } } }}>Імпорт налаштувань</Button>
        </div>
      </Section>
      <Field label=""><span /></Field>
    </div></div>
  )
}
