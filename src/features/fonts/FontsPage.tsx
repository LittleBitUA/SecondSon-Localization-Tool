import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Plus, Trash2 } from 'lucide-react'
import { api } from '../../lib/api'
import type { AtlasPng, FontEdits, FontInfo, GlyphEdit, GlyphInfo } from '../../lib/types'
import { useApp } from '../../store/app'
import { Badge, Button, Empty, Field, inputCls, selectCls } from '../../components/ui'

const CH = ['R', 'G', 'B', 'A']
const hex = (n: number) => n.toString(16).toUpperCase().padStart(4, '0')
const fontName = (id: number) => (id === 0xffffffff ? 'іконки' : String(id))

/** Atlas viewer, glyph table, metric editing and alias glyphs.  Edits are stored in the project and
 *  applied (and verified) by the next build. */
export function FontsPage() {
  const app = useApp()
  const [source, setSource] = useState<'original' | 'build'>('original')
  const [fonts, setFonts] = useState<FontInfo[]>([])
  const [fid, setFid] = useState<number>(0)
  const [glyphs, setGlyphs] = useState<GlyphInfo[]>([])
  const [mip, setMip] = useState(0)
  const [chan, setChan] = useState(3)
  const [img, setImg] = useState<AtlasPng | null>(null)
  const [sel, setSel] = useState<number | null>(null)
  const [edits, setEdits] = useState<FontEdits>({ glyphEdits: [], extraAliases: [] })
  const [q, setQ] = useState('')
  const [err, setErr] = useState('')
  const [al, setAl] = useState({ nw: '', src: '' })
  const wrap = useRef<HTMLDivElement>(null)

  useEffect(() => { api.fontEditsGet().then(setEdits).catch(() => {}) }, [])
  useEffect(() => {
    setErr('')
    api.fontsList(source).then((f) => { setFonts(f); if (!f.find((x) => x.id === fid)) setFid(f[0]?.id ?? 0) }).catch((e) => { setFonts([]); setErr(e.message) })
  }, [source]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { api.fontGlyphs(source, fid).then(setGlyphs).catch((e) => { setGlyphs([]); setErr(e.message) }) }, [source, fid])
  useEffect(() => { api.fontAtlas(source, fid, mip, chan).then(setImg).catch(() => setImg(null)) }, [source, fid, mip, chan])

  const info = fonts.find((f) => f.id === fid)
  const shown = useMemo(() => {
    const t = q.trim().toLowerCase()
    return glyphs.filter((g) => !t || hex(g.cp).toLowerCase().includes(t) || String.fromCodePoint(g.cp).toLowerCase() === t)
  }, [glyphs, q])
  const g = glyphs.find((x) => x.cp === sel) ?? null
  const ed = edits.glyphEdits.find((e) => e.font === fid && e.cp === sel)
  const saveEdits = useCallback(async (n: FontEdits) => { setEdits(n); try { await api.fontEditsSet(n) } catch (e) { app.toast('err', (e as Error).message) } }, [app])
  const setField = (k: keyof GlyphEdit, v: string) => {
    if (sel == null) return
    const cur: GlyphEdit = ed ?? { font: fid, cp: sel }
    const nx = { ...cur, [k]: v === '' ? null : Number(v) }
    saveEdits({ ...edits, glyphEdits: [...edits.glyphEdits.filter((e) => !(e.font === fid && e.cp === sel)), nx] })
  }
  const val = (k: 'x' | 'y' | 'w' | 'h' | 'xoff' | 'yoff' | 'adv') => (ed?.[k] ?? (g ? g[k] : '')) as number | string
  const scale = mip === 0 ? 2 : 4

  return (
    <div className="flex h-full flex-col p-5"><div className="mx-auto flex min-h-0 w-full max-w-[1400px] flex-1 flex-col gap-3">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="mr-2 text-[20px] font-bold">Шрифти і гліфи</h1>
        <select className={selectCls} value={source} onChange={(e) => setSource(e.target.value as never)} aria-label="Джерело"><option value="original">Оригінальний EN XPPS</option><option value="build">Остання збірка (з українськими гліфами)</option></select>
        <select className={selectCls} value={fid} onChange={(e) => { setFid(Number(e.target.value)); setSel(null) }} aria-label="Шрифт">{fonts.map((f) => <option key={f.id} value={f.id}>Шрифт {fontName(f.id)} · {f.glyphCount} гліфів</option>)}</select>
        <select className={selectCls} value={chan} onChange={(e) => setChan(Number(e.target.value))} aria-label="Канал"><option value={-1}>Усі канали (RGB)</option>{CH.map((c, i) => <option key={c} value={i}>Канал {c}</option>)}</select>
        <select className={selectCls} value={mip} onChange={(e) => setMip(Number(e.target.value))} aria-label="Mip">{Array.from({ length: info?.mips ?? 1 }, (_, i) => <option key={i} value={i}>Mip {i}</option>)}</select>
        {info && <Badge color="#ff6a1a">атлас {info.atlasWidth}×{info.atlasHeight} · рядок {info.lineHeight}px</Badge>}
      </div>
      {err && <div className="rounded-md border border-warn/40 bg-warn/10 px-3 py-2 text-[12.5px] text-warn">{err}</div>}
      <div className="grid min-h-0 flex-1 grid-cols-[minmax(420px,1fr)_minmax(420px,1.1fr)] gap-4">
        <div className="flex min-h-0 flex-col rounded-xl border border-border bg-surface">
          <div className="p-2"><input className={inputCls + ' h-8'} placeholder="Пошук: код (04 1F) або символ" value={q} onChange={(e) => setQ(e.target.value)} /></div>
          <div className="min-h-0 flex-1 overflow-auto"><table className="w-full text-[12px]"><thead className="sticky top-0 bg-surface text-muted"><tr>{['U+', '', 'x', 'y', 'w', 'h', 'xoff', 'yoff', 'adv', 'кан'].map((h, i) => <th key={i} className="px-1.5 py-1 text-center font-normal">{h}</th>)}</tr></thead>
            <tbody>{shown.map((x) => { const e = edits.glyphEdits.find((z) => z.font === fid && z.cp === x.cp); return (
              <tr key={x.cp} onClick={() => setSel(x.cp)} className={`cursor-default border-t border-border/50 text-center ${sel === x.cp ? 'row-selected' : 'hover:bg-elevated/60'}`}>
                <td className="px-1.5 py-1 font-mono">{hex(x.cp)}{e && <span className="ml-1 text-accent">●</span>}</td><td className="text-[14px]">{x.cp >= 32 && x.cp < 0xd800 ? String.fromCodePoint(x.cp) : ''}</td>
                <td>{x.x}</td><td>{x.y}</td><td>{x.w}</td><td>{x.h}</td><td>{x.xoff}</td><td>{x.yoff}</td><td>{x.adv}</td><td>{x.channel < 0 ? '—' : CH[x.channel]}</td></tr>) })}</tbody></table></div>
        </div>
        <div className="flex min-h-0 flex-col gap-3">
          <div className="rounded-xl border border-border bg-surface p-3">
            <div className="mb-2 text-[13px] font-semibold">{g ? <>Метрики гліфа U+{hex(g.cp)} {g.cp >= 32 ? `«${String.fromCodePoint(g.cp)}»` : ''}</> : 'Виберіть гліф у таблиці'}</div>
            {g && <div className="grid grid-cols-7 gap-2">{(['x', 'y', 'w', 'h', 'xoff', 'yoff', 'adv'] as const).map((k) => <Field key={k} label={k}><input type="number" className={inputCls + ' h-8 px-1.5'} value={val(k)} onChange={(e) => setField(k, e.target.value)} /></Field>)}</div>}
            {g && ed && <div className="mt-2 flex items-center gap-3 text-[12px] text-accent">Зміну буде застосовано при збірці. <Button size="sm" variant="ghost" onClick={() => saveEdits({ ...edits, glyphEdits: edits.glyphEdits.filter((e) => !(e.font === fid && e.cp === sel)) })}>Скасувати зміну</Button></div>}
            <p className="mt-2 text-[11.5px] text-muted">Редагуються лише поля запису гліфа (xoff — зсув, yoff — відступ від верху рядка, adv — крок). Пікселі атласу не змінюються. Результат перевіряється під час збірки.</p>
          </div>
          <div className="rounded-xl border border-border bg-surface p-3">
            <div className="mb-2 text-[13px] font-semibold">Alias-гліфи (новий код використовує піксели наявного)</div>
            <div className="flex items-end gap-2"><Field label="Новий U+ (hex)"><input className={inputCls + ' h-8 w-28'} value={al.nw} onChange={(e) => setAl({ ...al, nw: e.target.value })} placeholder="2014" /></Field><Field label="Джерело U+ (hex)"><input className={inputCls + ' h-8 w-28'} value={al.src} onChange={(e) => setAl({ ...al, src: e.target.value })} placeholder="002D" /></Field>
              <Button size="sm" onClick={() => { const n = parseInt(al.nw, 16), s = parseInt(al.src, 16); if (!Number.isFinite(n) || !Number.isFinite(s)) return app.toast('err', 'Коди мають бути hex'); saveEdits({ ...edits, extraAliases: [...edits.extraAliases, [fid, n, s]] }); setAl({ nw: '', src: '' }) }}><Plus size={14} /> Додати</Button></div>
            <div className="mt-2 flex flex-wrap gap-2">{edits.extraAliases.map((a, i) => <span key={i} className="flex items-center gap-2 rounded-md border border-border bg-elevated px-2 py-1 text-[12px]">шр.{fontName(a[0])}: U+{hex(a[1])} → U+{hex(a[2])}<button className="text-muted hover:text-err" aria-label="Видалити" onClick={() => saveEdits({ ...edits, extraAliases: edits.extraAliases.filter((_, k) => k !== i) })}><Trash2 size={13} /></button></span>)}</div>
          </div>
          <div ref={wrap} className="min-h-0 flex-1 overflow-auto rounded-xl border border-border bg-[#0b0d10] p-2">
            {!img ? <Empty title="Атлас недоступний" /> : (
              <div className="relative inline-block" style={{ width: img.width * scale, height: img.height * scale }}>
                <img src={img.dataUrl} alt={`Атлас шрифту ${fontName(fid)}`} width={img.width * scale} height={img.height * scale} style={{ imageRendering: 'pixelated' }} />
                {g && mip === 0 && g.w > 0 && <div className="pointer-events-none absolute border border-accent" style={{ left: g.x * scale, top: g.y * scale, width: g.w * scale, height: g.h * scale, boxShadow: '0 0 0 1px rgba(0,0,0,.6)' }} />}
              </div>)}
          </div>
        </div>
      </div>
    </div></div>
  )
}
