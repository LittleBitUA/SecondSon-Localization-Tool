import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'
import type * as T from './types'

export const inTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

/** snake_case -> camelCase for objects that Rust serialised without rename (engine reports). */
export function camel<V>(v: V): V {
  if (Array.isArray(v)) return v.map(camel) as unknown as V
  if (v && typeof v === 'object') {
    const o: Record<string, unknown> = {}
    for (const [k, x] of Object.entries(v as Record<string, unknown>)) {
      o[k.replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase())] = camel(x)
    }
    return o as V
  }
  return v
}

async function call<R>(cmd: string, args?: Record<string, unknown>): Promise<R> {
  if (!inTauri()) throw new Error('Це застосунок для робочого столу: запустіть його через Tauri (pnpm tauri dev / встановлена програма).')
  try {
    return await invoke<R>(cmd, args)
  } catch (e) {
    throw new Error(typeof e === 'string' ? e : (e as Error)?.message ?? String(e))
  }
}

export const api = {
  version: () => call<string>('app_version'),
  // project
  projectCreate: (req: { enPath: string; ruPath: string; dbPath: string; txtPath?: string | null; name?: string }) =>
    call<T.ProjectInfo>('project_create', { req }),
  projectOpen: (dbPath: string) => call<T.ProjectInfo>('project_open', { dbPath }),
  projectRelink: (req: { enPath?: string | null; ruPath?: string | null; gamePath?: string | null }) => call<T.ProjectInfo>('project_relink', { req }),
  langsScan: (dir: string) => call<T.LangFile[]>('langs_scan', { dir }),
  langsDefaultOut: () => call<string>('langs_default_out'),
  langsExport: (dir: string, outDir: string, codes: string[]) => call<T.LangResult[]>('langs_export', { dir, outDir, codes }),
  projectClose: () => call<void>('project_close'),
  projectInfo: () => call<T.ProjectInfo>('project_info'),
  projectSetMeta: (key: string, value: string) => call<void>('project_set_meta', { key, value }),
  backupNow: (keep: number) => call<string>('backup_now', { keep }),
  // segments
  segments: (q: T.SegQuery) => call<T.SegPage>('segments_query', { q }),
  position: (q: T.SegQuery, id: number) => call<number | null>('segment_position', { q, id }),
  segment: (id: number, qaSettings: T.QaSettings) => call<T.SegDetail>('segment_get', { id, qaSettings }),
  save: (id: number, req: T.SaveReq) => call<T.SegRow>('segment_save', { id, req }),
  bulk: (ids: number[], req: T.SaveReq) => call<number>('segments_bulk', { ids, req }),
  copySource: (ids: number[]) => call<number>('segments_copy_source', { ids }),
  history: (segmentId: number | null, limit: number) => call<T.HistoryRow[]>('history_list', { segmentId, limit }),
  undoBatch: (batch: number) => call<number>('history_undo', { batch }),
  // QA / search
  qaRun: (settings: T.QaSettings) => call<T.QaIssue[]>('qa_run', { settings }),
  qaIgnore: (id: number, code: string, on: boolean) => call<void>('qa_ignore', { id, code, on }),
  search: (opts: T.SearchOpts) => call<T.Hit[]>('search_run', { opts }),
  replacePreview: (opts: T.SearchOpts, withText: string) => call<T.ReplaceItem[]>('replace_preview', { opts, with: withText }),
  replaceApply: (items: T.ReplaceItem[]) => call<number>('replace_apply', { items }),
  // glossary
  glossary: (text?: string, category?: string) => call<T.GlossaryEntry[]>('glossary_list', { text: text ?? null, category: category ?? null }),
  glossaryUpsert: (entry: T.GlossaryEntry) => call<number>('glossary_upsert', { entry }),
  glossaryDelete: (id: number) => call<void>('glossary_delete', { id }),
  glossaryProblems: () => call<T.GlossaryProblems>('glossary_problems'),
  glossaryImport: (path: string) => call<[number, number]>('glossary_import', { path }),
  glossaryExport: (path: string) => call<number>('glossary_export', { path }),
  // TM
  tmLookup: (text: string, minScore: number) => call<T.TmMatch[]>('tm_lookup', { text, minScore }),
  tmSearch: (q: string) => call<T.TmMatch[]>('tm_search', { q }),
  tmDelete: (id: number) => call<void>('tm_delete', { id }),
  tmCount: () => call<number>('tm_count'),
  tmConflicts: () => call<[string, string[]][]>('tm_conflicts'),
  tmImport: (path: string) => call<[number, number]>('tm_import_tmx', { path }),
  tmExport: (path: string) => call<number>('tm_export_tmx', { path }),
  tmRebuild: () => call<number>('tm_rebuild'),
  // stats / text io / build
  stats: (full = false) => call<T.Stats>('stats_get', { full }),
  textExport: (kind: string, path: string) => call<number>('text_export', { kind, path }),
  textImport: (kind: string, path: string) => call<T.ImportResult>('text_import', { kind, path }),
  build: async (opts: T.BuildOpts) => camel(await call<T.BuildResult>('build_run', { opts })),
  xppsToTxt: (enPath: string, outPath: string) => call<number>('xpps_to_txt', { enPath, outPath }),
  gameDetect: (enPath?: string) => call<T.GameDir[]>('game_detect', { enPath: enPath ?? null }),
  portableDefaults: () => call<{ en: string | null; ru: string | null; txt: string | null; dict: string | null; enP: string | null; txtP: string | null }>('portable_defaults'),
  quickBuild: async (opts: { enPath: string; ruPath: string; txtPath: string; gameDir: string; fonts: number[]; install: boolean; confirmOverwrite: boolean; enPPath?: string | null }) => camel(await call<T.BuildResult>('quick_build', { opts })),
  pDetect: (txtPath: string, hintDirs: string[]) => call<{ en: string | null; game: string | null; label: string; message: string }>('p_detect', { txtPath, hintDirs }),
  txtAttachP: (mainTxt: string, pTxt: string) => call<number>('txt_attach_p', { mainTxt, pTxt }),
  // fonts
  fontsList: (source: string) => call<T.FontInfo[]>('fonts_list', { source }).then(camel),
  fontGlyphs: (source: string, fontId: number) => call<T.GlyphInfo[]>('font_glyphs', { source, fontId }).then(camel),
  fontAtlas: (source: string, fontId: number, mip: number, channel: number) => call<T.AtlasPng>('font_atlas', { source, fontId, mip, channel }).then(camel),
  fontEditsGet: () => call<T.FontEdits>('font_edits_get').then(camel),
  fontEditsSet: (edits: T.FontEdits) => call<void>('font_edits_set', { edits }),
  // settings / files
  settingsLoad: () => call<string | null>('settings_load'),
  settingsSave: (json: string) => call<void>('settings_save', { json }),
  writeText: (path: string, content: string) => call<void>('write_text_file', { path, content }),
  readText: (path: string) => call<string>('read_text_file', { path }),
  exists: (path: string) => call<boolean>('path_exists', { path }),
  onBuildProgress: (cb: (m: string) => void) => (inTauri() ? listen<string>('build-progress', (e) => cb(e.payload)) : Promise.resolve(() => {})),
}

export async function pickFile(filters: { name: string; extensions: string[] }[], title?: string): Promise<string | null> {
  if (!inTauri()) return null
  const r = await openDialog({ multiple: false, directory: false, filters, title })
  return typeof r === 'string' ? r : null
}
export async function pickFolder(title?: string): Promise<string | null> {
  if (!inTauri()) return null
  const r = await openDialog({ multiple: false, directory: true, title })
  return typeof r === 'string' ? r : null
}
export async function pickSave(defaultPath: string, filters: { name: string; extensions: string[] }[]): Promise<string | null> {
  if (!inTauri()) return null
  return (await saveDialog({ defaultPath, filters })) ?? null
}
