use crate::{ATTACHMENTS_DIR, DB_FILE};
use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use std::fs;
use std::path::{Path, PathBuf};

/// A notebook that holds notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notebook {
    pub id: i64,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
}

/// One note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: i64,
    pub notebook_id: i64,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub trashed: bool,
    pub created_at: String,
    pub updated_at: String,
    pub tags: Vec<String>,
}

/// A file copied onto a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: i64,
    pub note_id: i64,
    pub filename: String,
    pub stored_name: String,
    pub size: i64,
    pub created_at: String,
}

/// How many notes currently carry a tag (trash excluded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagCount {
    pub name: String,
    pub count: i64,
}

/// Which notes to list.
#[derive(Debug, Clone, Default)]
pub struct ListFilter {
    pub notebook_id: Option<i64>,
    pub tag: Option<String>,
    pub query: Option<String>,
    pub pinned_only: bool,
    pub trash: bool,
}

/// Store errors the app can show.
#[derive(Debug, thiserror::Error)]
pub enum NotebookError {
    #[error("{0}")]
    Message(String),
    #[error("database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
}

/// Open SQLite store plus the folder that holds attachment files.
pub struct Store {
    conn: Connection,
    data_dir: PathBuf,
}

impl Store {
    /// Open (or create) the store in `data_dir`. Creates a default notebook when the store is empty.
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, NotebookError> {
        let data_dir = data_dir.as_ref().to_path_buf();
        fs::create_dir_all(&data_dir)?;
        fs::create_dir_all(data_dir.join(ATTACHMENTS_DIR))?;
        let conn = Connection::open(data_dir.join(DB_FILE))?;
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS notebooks (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS notes (
                id INTEGER PRIMARY KEY,
                notebook_id INTEGER NOT NULL REFERENCES notebooks(id),
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                trashed INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS tags (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE
            );
            CREATE TABLE IF NOT EXISTS note_tags (
                note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
                PRIMARY KEY (note_id, tag_id)
            );
            CREATE TABLE IF NOT EXISTS attachments (
                id INTEGER PRIMARY KEY,
                note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                filename TEXT NOT NULL,
                stored_name TEXT NOT NULL,
                size INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(title, body);
            ",
        )?;
        let mut store = Self { conn, data_dir };
        if store.list_notebooks()?.is_empty() {
            store.create_notebook("Notes")?;
        }
        Ok(store)
    }

    /// Folder that holds the database and attachments.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Path of a stored attachment file.
    pub fn attachment_path(&self, attachment: &Attachment) -> PathBuf {
        self.data_dir.join(ATTACHMENTS_DIR).join(&attachment.stored_name)
    }

    pub fn list_notebooks(&self) -> Result<Vec<Notebook>, NotebookError> {
        let mut stmt = self.conn.prepare("SELECT id, name, created_at, updated_at FROM notebooks ORDER BY name COLLATE NOCASE, id")?;
        let rows = stmt.query_map([], |row| Ok(Notebook { id: row.get(0)?, name: row.get(1)?, created_at: row.get(2)?, updated_at: row.get(3)? }))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn create_notebook(&mut self, name: &str) -> Result<Notebook, NotebookError> {
        let name = clean_name(name, "Notebook")?;
        let now = now();
        self.conn.execute("INSERT INTO notebooks (name, created_at, updated_at) VALUES (?1, ?2, ?2)", params![name, now])?;
        self.notebook(self.conn.last_insert_rowid())
    }

    pub fn rename_notebook(&mut self, id: i64, name: &str) -> Result<Notebook, NotebookError> {
        let name = clean_name(name, "Notebook")?;
        let now = now();
        let n = self.conn.execute("UPDATE notebooks SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now, id])?;
        if n == 0 {
            return Err(NotebookError::Message("That notebook is gone.".into()));
        }
        self.notebook(id)
    }

    /// Delete a notebook. Its notes go to the trash. The last notebook cannot be deleted.
    pub fn delete_notebook(&mut self, id: i64) -> Result<(), NotebookError> {
        let count: i64 = self.conn.query_row("SELECT COUNT(*) FROM notebooks", [], |r| r.get(0))?;
        if count <= 1 {
            return Err(NotebookError::Message("Keep at least one notebook.".into()));
        }
        self.notebook(id)?;
        let now = now();
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE notes SET trashed = 1, pinned = 0, updated_at = ?1 WHERE notebook_id = ?2 AND trashed = 0", params![now, id])?;
        // Notes in the trash still point at the notebook; move them to the first remaining notebook
        // so the foreign key can drop this one, and leave them in the trash.
        let fallback: i64 = tx.query_row("SELECT id FROM notebooks WHERE id != ?1 ORDER BY id LIMIT 1", params![id], |r| r.get(0))?;
        tx.execute("UPDATE notes SET notebook_id = ?1 WHERE notebook_id = ?2", params![fallback, id])?;
        tx.execute("DELETE FROM notebooks WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn notebook(&self, id: i64) -> Result<Notebook, NotebookError> {
        self.conn
            .query_row("SELECT id, name, created_at, updated_at FROM notebooks WHERE id = ?1", params![id], |row| {
                Ok(Notebook { id: row.get(0)?, name: row.get(1)?, created_at: row.get(2)?, updated_at: row.get(3)? })
            })
            .optional()?
            .ok_or_else(|| NotebookError::Message("That notebook is gone.".into()))
    }

    pub fn create_note(&mut self, notebook_id: i64, title: &str, body: &str) -> Result<Note, NotebookError> {
        self.notebook(notebook_id)?;
        let now = now();
        let title = title.trim();
        self.conn.execute(
            "INSERT INTO notes (notebook_id, title, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![notebook_id, title, body, now],
        )?;
        let id = self.conn.last_insert_rowid();
        self.index_note(id, title, body)?;
        self.note(id)
    }

    pub fn update_note(&mut self, id: i64, title: &str, body: &str) -> Result<Note, NotebookError> {
        let current = self.note(id)?;
        if current.trashed {
            return Err(NotebookError::Message("Restore this note before editing it.".into()));
        }
        let now = now();
        let title = title.trim();
        self.conn.execute("UPDATE notes SET title = ?1, body = ?2, updated_at = ?3 WHERE id = ?4", params![title, body, now, id])?;
        self.conn.execute("UPDATE notebooks SET updated_at = ?1 WHERE id = ?2", params![now, current.notebook_id])?;
        self.index_note(id, title, body)?;
        self.note(id)
    }

    pub fn move_note(&mut self, id: i64, notebook_id: i64) -> Result<Note, NotebookError> {
        self.notebook(notebook_id)?;
        let current = self.note(id)?;
        if current.trashed {
            return Err(NotebookError::Message("Restore this note before moving it.".into()));
        }
        let now = now();
        self.conn.execute("UPDATE notes SET notebook_id = ?1, updated_at = ?2 WHERE id = ?3", params![notebook_id, now, id])?;
        self.note(id)
    }

    pub fn set_pinned(&mut self, id: i64, pinned: bool) -> Result<Note, NotebookError> {
        let current = self.note(id)?;
        if current.trashed {
            return Err(NotebookError::Message("Restore this note before pinning it.".into()));
        }
        let now = now();
        self.conn.execute("UPDATE notes SET pinned = ?1, updated_at = ?2 WHERE id = ?3", params![pinned as i64, now, id])?;
        self.note(id)
    }

    pub fn trash_note(&mut self, id: i64) -> Result<Note, NotebookError> {
        self.note(id)?;
        let now = now();
        self.conn.execute("UPDATE notes SET trashed = 1, pinned = 0, updated_at = ?1 WHERE id = ?2", params![now, id])?;
        self.note(id)
    }

    pub fn restore_note(&mut self, id: i64) -> Result<Note, NotebookError> {
        let note = self.note(id)?;
        if !note.trashed {
            return Ok(note);
        }
        // If the original notebook was deleted, the note already sits on a remaining notebook.
        self.notebook(note.notebook_id)?;
        let now = now();
        self.conn.execute("UPDATE notes SET trashed = 0, updated_at = ?1 WHERE id = ?2", params![now, id])?;
        self.note(id)
    }

    pub fn delete_forever(&mut self, id: i64) -> Result<(), NotebookError> {
        let note = self.note(id)?;
        if !note.trashed {
            return Err(NotebookError::Message("Move the note to the trash first.".into()));
        }
        for attachment in self.list_attachments(id)? {
            let path = self.attachment_path(&attachment);
            let _ = fs::remove_file(path);
        }
        self.conn.execute("DELETE FROM notes_fts WHERE rowid = ?1", params![id])?;
        self.conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        self.cleanup_unused_tags()?;
        Ok(())
    }

    pub fn empty_trash(&mut self) -> Result<usize, NotebookError> {
        let ids: Vec<i64> = {
            let mut stmt = self.conn.prepare("SELECT id FROM notes WHERE trashed = 1")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let n = ids.len();
        for id in ids {
            self.delete_forever(id)?;
        }
        Ok(n)
    }

    pub fn note(&self, id: i64) -> Result<Note, NotebookError> {
        let mut note = self
            .conn
            .query_row("SELECT id, notebook_id, title, body, pinned, trashed, created_at, updated_at FROM notes WHERE id = ?1", params![id], |row| {
                Ok(Note {
                    id: row.get(0)?,
                    notebook_id: row.get(1)?,
                    title: row.get(2)?,
                    body: row.get(3)?,
                    pinned: row.get::<_, i64>(4)? != 0,
                    trashed: row.get::<_, i64>(5)? != 0,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                    tags: Vec::new(),
                })
            })
            .optional()?
            .ok_or_else(|| NotebookError::Message("That note is gone.".into()))?;
        note.tags = self.tags_for(id)?;
        Ok(note)
    }

    pub fn list_notes(&self, filter: &ListFilter) -> Result<Vec<Note>, NotebookError> {
        let mut sql = String::from("SELECT n.id FROM notes n WHERE n.trashed = ?1");
        let trash_flag: i64 = if filter.trash { 1 } else { 0 };
        let mut args: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(trash_flag)];

        if let Some(notebook_id) = filter.notebook_id {
            sql.push_str(" AND n.notebook_id = ?");
            args.push(Box::new(notebook_id));
        }
        if filter.pinned_only {
            sql.push_str(" AND n.pinned = 1");
        }
        if let Some(tag) = filter.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            sql.push_str(" AND n.id IN (SELECT nt.note_id FROM note_tags nt JOIN tags t ON t.id = nt.tag_id WHERE t.name = ? COLLATE NOCASE)");
            args.push(Box::new(tag.to_string()));
        }
        if let Some(query) = filter.query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            if let Some(fts) = fts_query(query) {
                sql.push_str(" AND n.id IN (SELECT rowid FROM notes_fts WHERE notes_fts MATCH ?)");
                args.push(Box::new(fts));
            } else {
                sql.push_str(" AND (n.title LIKE ? OR n.body LIKE ?)");
                let like = format!("%{query}%");
                args.push(Box::new(like.clone()));
                args.push(Box::new(like));
            }
        }
        sql.push_str(" ORDER BY n.pinned DESC, n.updated_at DESC, n.id DESC");

        let mut stmt = self.conn.prepare(&sql)?;
        let params: Vec<&dyn rusqlite::types::ToSql> = args.iter().map(|a| a.as_ref()).collect();
        let ids = stmt.query_map(params.as_slice(), |r| r.get::<_, i64>(0))?.collect::<Result<Vec<_>, _>>()?;
        ids.into_iter().map(|id| self.note(id)).collect()
    }

    pub fn add_tag(&mut self, note_id: i64, tag: &str) -> Result<Note, NotebookError> {
        let note = self.note(note_id)?;
        if note.trashed {
            return Err(NotebookError::Message("Restore this note before tagging it.".into()));
        }
        let tag = clean_name(tag, "Tag")?;
        self.conn.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", params![tag])?;
        let tag_id: i64 = self.conn.query_row("SELECT id FROM tags WHERE name = ?1", params![tag], |r| r.get(0))?;
        self.conn.execute("INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)", params![note_id, tag_id])?;
        let now = now();
        self.conn.execute("UPDATE notes SET updated_at = ?1 WHERE id = ?2", params![now, note_id])?;
        self.note(note_id)
    }

    pub fn remove_tag(&mut self, note_id: i64, tag: &str) -> Result<Note, NotebookError> {
        self.note(note_id)?;
        self.conn.execute(
            "DELETE FROM note_tags WHERE note_id = ?1 AND tag_id IN (SELECT id FROM tags WHERE name = ?2 COLLATE NOCASE)",
            params![note_id, tag.trim()],
        )?;
        self.cleanup_unused_tags()?;
        let now = now();
        self.conn.execute("UPDATE notes SET updated_at = ?1 WHERE id = ?2", params![now, note_id])?;
        self.note(note_id)
    }

    pub fn list_tags(&self) -> Result<Vec<TagCount>, NotebookError> {
        let mut stmt = self.conn.prepare(
            "
            SELECT t.name, COUNT(n.id)
            FROM tags t
            JOIN note_tags nt ON nt.tag_id = t.id
            JOIN notes n ON n.id = nt.note_id AND n.trashed = 0
            GROUP BY t.id
            ORDER BY t.name COLLATE NOCASE
            ",
        )?;
        let rows = stmt.query_map([], |row| Ok(TagCount { name: row.get(0)?, count: row.get(1)? }))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn add_attachment(&mut self, note_id: i64, source: &Path) -> Result<Attachment, NotebookError> {
        let note = self.note(note_id)?;
        if note.trashed {
            return Err(NotebookError::Message("Restore this note before attaching a file.".into()));
        }
        let filename = source.file_name().and_then(|n| n.to_str()).ok_or_else(|| NotebookError::Message("That file has no name.".into()))?.to_string();
        let bytes = fs::read(source)?;
        let size = bytes.len() as i64;
        let now = now();
        self.conn.execute(
            "INSERT INTO attachments (note_id, filename, stored_name, size, created_at) VALUES (?1, ?2, '', ?3, ?4)",
            params![note_id, filename, size, now],
        )?;
        let id = self.conn.last_insert_rowid();
        let stored_name = format!("{id}_{}", sanitize_filename(&filename));
        let dest = self.data_dir.join(ATTACHMENTS_DIR).join(&stored_name);
        fs::write(&dest, bytes)?;
        self.conn.execute("UPDATE attachments SET stored_name = ?1 WHERE id = ?2", params![stored_name, id])?;
        self.conn.execute("UPDATE notes SET updated_at = ?1 WHERE id = ?2", params![now, note_id])?;
        self.attachment(id)
    }

    pub fn list_attachments(&self, note_id: i64) -> Result<Vec<Attachment>, NotebookError> {
        let mut stmt = self.conn.prepare("SELECT id, note_id, filename, stored_name, size, created_at FROM attachments WHERE note_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map(params![note_id], |row| {
            Ok(Attachment {
                id: row.get(0)?,
                note_id: row.get(1)?,
                filename: row.get(2)?,
                stored_name: row.get(3)?,
                size: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn remove_attachment(&mut self, id: i64) -> Result<(), NotebookError> {
        let attachment = self.attachment(id)?;
        let path = self.attachment_path(&attachment);
        let _ = fs::remove_file(path);
        self.conn.execute("DELETE FROM attachments WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn attachment(&self, id: i64) -> Result<Attachment, NotebookError> {
        self.conn
            .query_row("SELECT id, note_id, filename, stored_name, size, created_at FROM attachments WHERE id = ?1", params![id], |row| {
                Ok(Attachment {
                    id: row.get(0)?,
                    note_id: row.get(1)?,
                    filename: row.get(2)?,
                    stored_name: row.get(3)?,
                    size: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })
            .optional()?
            .ok_or_else(|| NotebookError::Message("That attachment is gone.".into()))
    }

    fn tags_for(&self, note_id: i64) -> Result<Vec<String>, NotebookError> {
        let mut stmt =
            self.conn.prepare("SELECT t.name FROM tags t JOIN note_tags nt ON nt.tag_id = t.id WHERE nt.note_id = ?1 ORDER BY t.name COLLATE NOCASE")?;
        let rows = stmt.query_map(params![note_id], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    fn index_note(&self, id: i64, title: &str, body: &str) -> Result<(), NotebookError> {
        self.conn.execute("DELETE FROM notes_fts WHERE rowid = ?1", params![id])?;
        self.conn.execute("INSERT INTO notes_fts (rowid, title, body) VALUES (?1, ?2, ?3)", params![id, title, body])?;
        Ok(())
    }

    fn cleanup_unused_tags(&self) -> Result<(), NotebookError> {
        self.conn.execute("DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM note_tags)", [])?;
        Ok(())
    }
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn clean_name(name: &str, kind: &str) -> Result<String, NotebookError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NotebookError::Message(format!("{kind} name cannot be empty.")));
    }
    if name.chars().count() > 80 {
        return Err(NotebookError::Message(format!("{kind} name is too long.")));
    }
    Ok(name.to_string())
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
    if cleaned.is_empty() { "file".into() } else { cleaned }
}

/// Turn a person's search words into an FTS5 query. Empty when nothing usable remains.
fn fts_query(query: &str) -> Option<String> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|term| term.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-').collect::<String>())
        .filter(|term| !term.is_empty())
        .map(|term| format!("\"{term}\"*"))
        .collect();
    if terms.is_empty() { None } else { Some(terms.join(" ")) }
}
