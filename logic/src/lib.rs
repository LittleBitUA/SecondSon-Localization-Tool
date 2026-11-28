//! Application logic of SecondSon Localization Studio.
//! Everything here is independent of Tauri and of the XPPS engine so it can be unit-tested alone.
pub mod db;
pub mod glossary;
pub mod qa;
pub mod search;
pub mod stats;
pub mod textutil;
pub mod tm;
pub mod types;

pub use db::Db;
pub use types::*;
