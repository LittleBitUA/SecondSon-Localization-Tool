// Monaco Editor, bundled locally (no CDN: the portable app must work offline).
// Only the editing features that make sense for subtitle text are loaded — no language services.
import 'monaco-editor/editor/browser/coreCommands.js'
import 'monaco-editor/editor/contrib/clipboard/browser/clipboard.js'
import 'monaco-editor/editor/contrib/contextmenu/browser/contextmenu.js'
import 'monaco-editor/editor/contrib/cursorUndo/browser/cursorUndo.js'
import 'monaco-editor/editor/contrib/find/browser/findController.js'
import 'monaco-editor/editor/contrib/linesOperations/browser/linesOperations.js'
import 'monaco-editor/editor/contrib/multicursor/browser/multicursor.js'
import 'monaco-editor/editor/contrib/wordOperations/browser/wordOperations.js'
import 'monaco-editor/editor/contrib/lineSelection/browser/lineSelection.js'
import 'monaco-editor/editor/contrib/caretOperations/browser/caretOperations.js'
import 'monaco-editor/editor/contrib/dnd/browser/dnd.js'
import 'monaco-editor/editor/contrib/readOnlyMessage/browser/contribution.js'
import 'monaco-editor/editor/contrib/placeholderText/browser/placeholderText.contribution.js'
import 'monaco-editor/editor/standalone/browser/quickAccess/standaloneCommandsQuickAccess.js'
import 'monaco-editor/editor/common/standaloneStrings.js'
import '../../node_modules/monaco-editor/esm/vs/base/browser/ui/codicons/codicon/codicon.css'
import '../../node_modules/monaco-editor/esm/vs/base/browser/ui/codicons/codicon/codicon-modifiers.css'
import * as monaco from 'monaco-editor/editor/editor.api.js'
import EditorWorker from 'monaco-editor/editor/editor.worker.js?worker'

let ready = false

const css = (name: string, fallback: string) => {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return v || fallback
}

export function setupMonaco(): typeof monaco {
  if (ready) return monaco
  ready = true
  ;(self as unknown as { MonacoEnvironment: unknown }).MonacoEnvironment = { getWorker: () => new EditorWorker() }
  const bg = css('--color-bg', '#0b0d10')
  monaco.editor.defineTheme('ss-dark', {
    base: 'vs-dark',
    inherit: false,
    rules: [],
    colors: {
      'editor.background': bg,
      'editor.foreground': css('--color-fg', '#f1f3f5'),
      'editorCursor.foreground': css('--color-accent', '#ff6a1a'),
      'editor.selectionBackground': '#ff6a1a55',
      'editor.inactiveSelectionBackground': '#ff6a1a30',
      'editor.lineHighlightBackground': '#00000000',
      'editorLineNumber.foreground': css('--color-muted', '#69717d'),
      'editorWhitespace.foreground': '#69717d80',
      'editorWidget.background': css('--color-elevated', '#1c2027'),
      'editorWidget.border': css('--color-border', '#2b3038'),
      'editorSuggestWidget.background': css('--color-elevated', '#1c2027'),
      'input.background': bg,
      'input.border': css('--color-border', '#2b3038'),
      'focusBorder': css('--color-accent', '#ff6a1a'),
      'scrollbarSlider.background': '#69717d55',
      'scrollbarSlider.hoverBackground': '#69717d88',
      'scrollbarSlider.activeBackground': '#69717daa',
      'menu.background': css('--color-elevated', '#1c2027'),
      'menu.foreground': css('--color-fg', '#f1f3f5'),
      'menu.selectionBackground': '#ff6a1a40',
      'menu.separatorBackground': css('--color-border', '#2b3038'),
    },
  })
  monaco.editor.setTheme('ss-dark')
  return monaco
}

export { monaco }
