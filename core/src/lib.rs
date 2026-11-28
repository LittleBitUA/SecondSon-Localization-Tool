//! `secondson-core`: XPPS (KCAP/KNLI) engine, text table, TXT/JSON/TSV formats and Ukrainian font
//! builder for inFAMOUS: Second Son.  A byte-exact port of the Python reference implementation.

pub mod atlas;
pub mod error;
pub mod fontview;
pub mod fonts;
pub mod langs;
pub mod pipeline;
pub mod resample;
pub mod text;
pub mod txtio;
pub mod uabuild;
pub mod verify;
pub mod xpps;

use std::path::Path;

pub use error::CoreError;
pub use fontview::{atlas_to_png_bytes, font_atlas_rgba, font_glyphs, list_fonts, AtlasImage, FontInfo, GlyphInfo};
pub use langs::{language_map, reference_txt, scan_languages, LangFile, ReferenceTxt};
pub use pipeline::{build, BuildReport, BuildRequest, GlyphEdit};
pub use txtio::{
    esc, export_json, export_tsv, export_txt, import_flat_csv, import_json, import_translation, import_tsv, import_txt,
    looks_like_flat_csv, parse_csv, split_p_section, unesc, P_MARK, EntryRef, ImportReport,
    SegmentGroup,
};

/// Python `txtio.groups(TextTable(Xpps.load(path)))`: same order and numbering.
pub fn load_groups(en_xpps: &Path) -> Result<Vec<SegmentGroup>, CoreError> {
    let r = std::panic::catch_unwind(|| -> Result<Vec<SegmentGroup>, CoreError> {
        let x = xpps::Xpps::load(en_xpps)?;
        let t = text::TextTable::new(&x)?;
        txtio::groups(&t)
    });
    match r {
        Ok(v) => v,
        Err(_) => Err(CoreError::Other("internal error while reading the text table".into())),
    }
}

/// Python `Xpps.describe()`.
pub fn xpps_info(path: &Path) -> Result<String, CoreError> {
    Ok(xpps::Xpps::load(path)?.describe())
}
