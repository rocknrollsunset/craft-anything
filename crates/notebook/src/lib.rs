//! Local store for a personal notebook: notebooks, notes, tags, search, pins, trash and attachments.
//!
//! Everything lives in one SQLite file plus an `attachments/` folder beside it. Nothing is sent
//! over the network. Tests open a store in a temporary folder, never the person's real notes.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod store;

pub use store::{Attachment, ListFilter, Note, Notebook, NotebookError, Store, TagCount};

/// File name of the SQLite database inside a data folder.
pub const DB_FILE: &str = "notebook.sqlite";
/// Folder name for copied attachments inside a data folder.
pub const ATTACHMENTS_DIR: &str = "attachments";
