// Monaco ships its ES modules without per-file typings; the public API types come from the package root.
declare module 'monaco-editor/editor/editor.api.js' {
  export * from 'monaco-editor'
}
declare module 'monaco-editor/editor/editor.worker.js?worker' {
  const W: { new (): Worker }
  export default W
}
declare module 'monaco-editor/*'
