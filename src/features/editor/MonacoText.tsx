import { useEffect, useLayoutEffect, useRef } from 'react'
import type * as M from 'monaco-editor/editor/editor.api.js'
import { comboOf, hotkeyBridge } from '../../lib/hotkeys'
import { setupMonaco } from '../../lib/monaco'
import { overflowSpans, tagSpans } from '../../lib/text'

export interface MonacoHandle {
  focus: () => void
  /** insert at the cursor (replacing the selection) */
  insert: (text: string) => void
}

interface Props {
  /** unique per (segment, part, side): every key keeps its own text and its own undo history */
  modelKey: string
  /** text to show when the key or `syncTok` changes (never re-applied while the user types) */
  value: string
  syncTok: number
  readOnly?: boolean
  onChange?: (v: string) => void
  onFocus?: () => void
  onBlur?: () => void
  fontSize: number
  mono: boolean
  showWhitespace: boolean
  /** characters per line; the part beyond it is underlined */
  limit?: number
  label: string
  placeholder?: string
  handleRef?: (h: MonacoHandle | null) => void
  className?: string
  style?: React.CSSProperties
}

// ---- models: one per (segment, part, side), least-recently-used ones are disposed ----------------
const MAX_MODELS = 120
const models = new Map<string, M.editor.ITextModel>()

function modelFor(monaco: typeof M, key: string, value: string): M.editor.ITextModel {
  let m = models.get(key)
  if (m && !m.isDisposed()) {
    models.delete(key)
    models.set(key, m) // move to the "recent" end
    return m
  }
  m = monaco.editor.createModel(value, 'plaintext')
  m.setEOL(monaco.editor.EndOfLineSequence.LF)
  models.set(key, m)
  if (models.size > MAX_MODELS) {
    for (const [k, old] of models) {
      if (models.size <= MAX_MODELS) break
      // never dispose a model that an editor is showing
      if (old !== m && !(old as unknown as { __shown?: boolean }).__shown) { old.dispose(); models.delete(k) }
    }
  }
  return m
}

const FONT_SANS = "'Segoe UI Variable', 'Segoe UI', Inter, system-ui, -apple-system, 'Helvetica Neue', Arial, sans-serif"
const FONT_MONO = "'Cascadia Mono', 'Cascadia Code', Consolas, 'SF Mono', Menlo, monospace"

/** Monaco editor for one piece of game text.  Plain text, word wrap, highlights tags and over-long lines. */
export function MonacoText(p: Props) {
  const host = useRef<HTMLDivElement>(null)
  const ed = useRef<M.editor.IStandaloneCodeEditor | null>(null)
  const deco = useRef<M.editor.IEditorDecorationsCollection | null>(null)
  const cb = useRef(p)
  cb.current = p
  const applying = useRef(false)

  const decorate = () => {
    const e = ed.current, m = e?.getModel()
    if (!e || !m) return
    const text = m.getValue()
    const list: M.editor.IModelDeltaDecoration[] = []
    const range = (s: number, t: number) => {
      const a = m.getPositionAt(s), b = m.getPositionAt(t)
      return { startLineNumber: a.lineNumber, startColumn: a.column, endLineNumber: b.lineNumber, endColumn: b.column }
    }
    for (const sp of tagSpans(text)) list.push({ range: range(sp.start, sp.end), options: { inlineClassName: 'ss-tag' } })
    for (const sp of overflowSpans(text, cb.current.limit ?? 0)) list.push({ range: range(sp.start, sp.end), options: { inlineClassName: 'ss-over' } })
    deco.current?.set(list)
  }

  // create the editor once
  useLayoutEffect(() => {
    const monaco = setupMonaco()
    const e = monaco.editor.create(host.current!, {
      model: null,
      theme: 'ss-dark',
      language: 'plaintext',
      automaticLayout: true,
      minimap: { enabled: false },
      lineNumbers: 'off',
      glyphMargin: false,
      folding: false,
      lineDecorationsWidth: 0,
      lineNumbersMinChars: 0,
      overviewRulerLanes: 0,
      overviewRulerBorder: false,
      hideCursorInOverviewRuler: true,
      renderLineHighlight: 'none',
      scrollBeyondLastLine: false,
      wordWrap: 'on',
      wrappingIndent: 'none',
      padding: { top: 8, bottom: 8 },
      scrollbar: { vertical: 'auto', horizontal: 'hidden', verticalScrollbarSize: 8, useShadows: false },
      quickSuggestions: false,
      suggestOnTriggerCharacters: false,
      wordBasedSuggestions: 'off',
      parameterHints: { enabled: false },
      occurrencesHighlight: 'off',
      selectionHighlight: false,
      matchBrackets: 'never',
      autoClosingBrackets: 'never',
      autoClosingQuotes: 'never',
      autoSurround: 'never',
      autoIndent: 'none',
      formatOnPaste: false,
      formatOnType: false,
      links: false,
      colorDecorators: false,
      codeLens: false,
      hover: { enabled: 'off' },
      renderControlCharacters: false,
      unicodeHighlight: { ambiguousCharacters: false, invisibleCharacters: false, nonBasicASCII: false, includeComments: false, includeStrings: false },
      unusualLineTerminators: 'off',
      stickyScroll: { enabled: false },
      dragAndDrop: true,
      contextmenu: true,
      cursorBlinking: 'smooth',
      cursorSmoothCaretAnimation: 'off',
      smoothScrolling: false,
      mouseWheelZoom: false,
      accessibilitySupport: 'off',
      ariaLabel: cb.current.label,
      placeholder: cb.current.placeholder,
      fontSize: cb.current.fontSize,
      fontFamily: cb.current.mono ? FONT_MONO : FONT_SANS,
      lineHeight: Math.round(cb.current.fontSize * 1.5),
      disableMonospaceOptimizations: !cb.current.mono,
      readOnly: !!cb.current.readOnly,
      renderWhitespace: cb.current.showWhitespace ? 'all' : 'none',
      fixedOverflowWidgets: true,
    })
    ed.current = e
    deco.current = e.createDecorationsCollection()
    const subs = [
      e.onDidChangeModelContent(() => {
        decorate()
        if (applying.current) return
        const m = e.getModel()
        if (m) cb.current.onChange?.(m.getValue())
      }),
      e.onDidFocusEditorText(() => cb.current.onFocus?.()),
      e.onDidBlurEditorText(() => cb.current.onBlur?.()),
    ]
    // app shortcuts (Ctrl+Enter, Ctrl+S, Ctrl+↓ …) must win over Monaco's own key bindings
    const el = host.current!
    const onKey = (ev: KeyboardEvent) => {
      if (!comboOf(ev)) return
      if (hotkeyBridge.handle?.(ev)) { ev.stopPropagation(); ev.preventDefault() }
    }
    el.addEventListener('keydown', onKey, true)
    cb.current.handleRef?.({
      focus: () => e.focus(),
      insert: (t) => {
        const sel = e.getSelection()
        if (!sel) return
        e.executeEdits('insert', [{ range: sel, text: t, forceMoveMarkers: true }])
        e.focus()
      },
    })
    return () => {
      cb.current.handleRef?.(null)
      el.removeEventListener('keydown', onKey, true)
      subs.forEach((s) => s.dispose())
      const m = e.getModel()
      if (m) (m as unknown as { __shown?: boolean }).__shown = false
      e.dispose()
      ed.current = null
    }
  }, [])

  // switch the shown text when the segment changes or the parent replaced the text on purpose
  useLayoutEffect(() => {
    const e = ed.current
    if (!e) return
    const monaco = setupMonaco()
    const prev = e.getModel()
    if (prev) (prev as unknown as { __shown?: boolean }).__shown = false
    const m = modelFor(monaco, p.modelKey, p.value)
    ;(m as unknown as { __shown?: boolean }).__shown = true
    if (e.getModel() !== m) e.setModel(m)
    if (m.getValue() !== p.value) {
      applying.current = true
      // keeps the undo history: undo returns to what was there before the replacement
      m.pushEditOperations([], [{ range: m.getFullModelRange(), text: p.value }], () => null)
      applying.current = false
    }
    e.setScrollTop(0)
    decorate()
  }, [p.modelKey, p.syncTok]) // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const e = ed.current
    if (!e) return
    e.updateOptions({
      readOnly: !!p.readOnly,
      fontSize: p.fontSize,
      lineHeight: Math.round(p.fontSize * 1.5),
      fontFamily: p.mono ? FONT_MONO : FONT_SANS,
      disableMonospaceOptimizations: !p.mono,
      renderWhitespace: p.showWhitespace ? 'all' : 'none',
      ariaLabel: p.label,
    })
  }, [p.readOnly, p.fontSize, p.mono, p.showWhitespace, p.label])

  useEffect(() => { decorate() }, [p.limit]) // eslint-disable-line react-hooks/exhaustive-deps

  return <div ref={host} className={p.className} style={p.style} />
}
