pub mod commands;
use commands::*;
use std::sync::{Arc, Mutex};

pub fn run() {
    let state: Shared = Arc::new(AppState { db: Mutex::new(None), glossary: Mutex::new(None) });
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            project_create, project_open, project_relink, langs_scan, langs_default_out, langs_export, project_close, project_info, project_set_meta, backup_now,
            segments_query, segment_position, segment_get, segment_save, segments_bulk, segments_copy_source, history_list, history_undo,
            qa_run, qa_ignore, search_run, replace_preview, replace_apply,
            glossary_list, glossary_upsert, glossary_delete, glossary_problems, glossary_import, glossary_export,
            tm_lookup, tm_search, tm_delete, tm_count, tm_conflicts, tm_import_tmx, tm_export_tmx, tm_rebuild,
            quick_build, game_detect, xpps_to_txt, txt_attach_p, p_detect, portable_defaults, fonts_list, font_glyphs, font_atlas, font_edits_get, font_edits_set, stats_get, text_export, text_import, build_run,
            settings_load, settings_save, write_text_file, read_text_file, path_exists, app_version
        ])
        .run(tauri::generate_context!())
        .expect("помилка запуску SecondSon Localization Studio");
}
