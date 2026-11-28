import { PanelRightOpen, PanelBottomOpen } from 'lucide-react'
import { useCallback } from 'react'
import { useSettings } from '../../store/settings'
import { Divider, IconButton, useResize } from '../../components/ui'
import { BottomPanel } from './BottomPanel'
import { RightPanel } from './RightPanel'
import { SegmentEditor } from './SegmentEditor'
import { SegmentTable } from './SegmentTable'

export function EditorPage() {
  const { s, set } = useSettings()
  const startW = s.rightWidth
  const startE = s.editorHeight
  const startB = s.bottomHeight
  const dragRight = useResize(useCallback((d) => set({ rightWidth: Math.max(280, Math.min(640, startW - d)) }), [set, startW]), 'x')
  const dragEditor = useResize(useCallback((d) => set({ editorHeight: Math.max(150, Math.min(520, startE - d)) }), [set, startE]), 'y')
  const dragBottom = useResize(useCallback((d) => set({ bottomHeight: Math.max(90, Math.min(420, startB - d)) }), [set, startB]), 'y')
  return (
    <div className="flex min-h-0 flex-1">
      <div className="flex min-w-0 flex-1 flex-col">
        <SegmentTable />
        <Divider axis="y" onDown={dragEditor} />
        <div style={{ height: s.editorHeight }} className="shrink-0"><SegmentEditor /></div>
        {s.bottomOpen ? (
          <>
            <Divider axis="y" onDown={dragBottom} />
            <div style={{ height: s.bottomHeight }} className="shrink-0"><BottomPanel /></div>
          </>
        ) : (
          <div className="flex h-7 shrink-0 items-center justify-end border-t border-border bg-surface px-2"><IconButton label="Показати нижню панель" onClick={() => set({ bottomOpen: true })}><PanelBottomOpen size={15} /></IconButton></div>
        )}
      </div>
      {s.rightOpen ? (
        <>
          <Divider axis="x" onDown={dragRight} />
          <div style={{ width: s.rightWidth }} className="shrink-0"><RightPanel /></div>
        </>
      ) : (
        <div className="flex w-9 shrink-0 flex-col items-center border-l border-border bg-surface py-2"><IconButton label="Показати праву панель" onClick={() => set({ rightOpen: true })}><PanelRightOpen size={16} /></IconButton></div>
      )}
    </div>
  )
}
