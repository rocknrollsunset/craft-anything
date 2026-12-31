use crate::paths::data_dir_from_args;
use notebook::{ListFilter, Store};
use std::path::PathBuf;

const COMMANDS: &[&str] = &[
    "notebooks",
    "notebook-create",
    "notebook-rename",
    "notebook-delete",
    "notes",
    "note-create",
    "note-show",
    "note-update",
    "note-tag",
    "note-untag",
    "note-pin",
    "note-unpin",
    "note-trash",
    "note-restore",
    "search",
    "attach",
];

pub fn is_cli(args: &[String]) -> bool {
    args.iter().any(|a| COMMANDS.contains(&a.as_str()))
}

pub fn help_text() -> &'static str {
    "\
Notebook — personal notes on this computer.

  notebook                         Open the window
  notebook --data-dir PATH         Use another folder for notes

Commands (same store as the window):
  notebook notebooks
  notebook notebook-create NAME
  notebook notebook-rename ID NAME
  notebook notebook-delete ID
  notebook notes [--notebook ID] [--tag TAG] [--trash] [--pinned]
  notebook note-create --notebook ID --title TITLE [--body TEXT]
  notebook note-show ID
  notebook note-update ID [--title TITLE] [--body TEXT]
  notebook note-tag ID TAG
  notebook note-untag ID TAG
  notebook note-pin ID
  notebook note-unpin ID
  notebook note-trash ID
  notebook note-restore ID
  notebook search QUERY
  notebook attach NOTE_ID FILE
"
}

pub fn run(args: &[String]) -> Result<(), String> {
    let data_dir = data_dir_from_args(args);
    let mut store = Store::open(&data_dir).map_err(|e| e.to_string())?;
    let parsed = Parsed::from_args(args)?;

    match parsed.command.as_str() {
        "notebooks" => {
            for nb in store.list_notebooks().map_err(|e| e.to_string())? {
                println!("{}\t{}", nb.id, nb.name);
            }
        }
        "notebook-create" => {
            let name = parsed.need_pos(0, "NAME")?;
            let nb = store.create_notebook(name).map_err(|e| e.to_string())?;
            println!("{}", nb.id);
        }
        "notebook-rename" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            let name = parsed.need_pos(1, "NAME")?;
            store.rename_notebook(id, name).map_err(|e| e.to_string())?;
            println!("renamed");
        }
        "notebook-delete" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            store.delete_notebook(id).map_err(|e| e.to_string())?;
            println!("deleted");
        }
        "notes" => {
            let filter = ListFilter {
                notebook_id: parsed.flag("--notebook").and_then(|v| v.parse().ok()),
                tag: parsed.flag("--tag").map(str::to_string),
                query: None,
                pinned_only: parsed.has("--pinned"),
                trash: parsed.has("--trash"),
            };
            print_notes(&store, &filter)?;
        }
        "note-create" => {
            let notebook_id = parse_id(parsed.flag("--notebook").ok_or("Need --notebook ID.")?)?;
            let title = parsed.flag("--title").unwrap_or("Untitled");
            let body = parsed.flag("--body").unwrap_or("");
            let note = store.create_note(notebook_id, title, body).map_err(|e| e.to_string())?;
            println!("{}", note.id);
        }
        "note-show" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            let note = store.note(id).map_err(|e| e.to_string())?;
            println!("id: {}", note.id);
            println!("notebook: {}", note.notebook_id);
            println!("title: {}", note.title);
            println!("pinned: {}", note.pinned);
            println!("trashed: {}", note.trashed);
            println!("created: {}", note.created_at);
            println!("updated: {}", note.updated_at);
            println!("tags: {}", note.tags.join(", "));
            println!("---");
            println!("{}", note.body);
        }
        "note-update" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            let current = store.note(id).map_err(|e| e.to_string())?;
            let title = parsed.flag("--title").unwrap_or(&current.title);
            let body = parsed.flag("--body").unwrap_or(&current.body);
            store.update_note(id, title, body).map_err(|e| e.to_string())?;
            println!("saved");
        }
        "note-tag" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            let tag = parsed.need_pos(1, "TAG")?;
            store.add_tag(id, tag).map_err(|e| e.to_string())?;
            println!("tagged");
        }
        "note-untag" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            let tag = parsed.need_pos(1, "TAG")?;
            store.remove_tag(id, tag).map_err(|e| e.to_string())?;
            println!("untagged");
        }
        "note-pin" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            store.set_pinned(id, true).map_err(|e| e.to_string())?;
            println!("pinned");
        }
        "note-unpin" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            store.set_pinned(id, false).map_err(|e| e.to_string())?;
            println!("unpinned");
        }
        "note-trash" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            store.trash_note(id).map_err(|e| e.to_string())?;
            println!("trashed");
        }
        "note-restore" => {
            let id = parse_id(parsed.need_pos(0, "ID")?)?;
            store.restore_note(id).map_err(|e| e.to_string())?;
            println!("restored");
        }
        "search" => {
            let query = parsed.positionals.join(" ");
            if query.trim().is_empty() {
                return Err("Need a search query.".into());
            }
            print_notes(&store, &ListFilter { query: Some(query), ..ListFilter::default() })?;
        }
        "attach" => {
            let id = parse_id(parsed.need_pos(0, "NOTE_ID")?)?;
            let file = parsed.need_pos(1, "FILE")?;
            let attached = store.add_attachment(id, PathBuf::from(file).as_path()).map_err(|e| e.to_string())?;
            println!("{}", attached.id);
        }
        other => return Err(format!("Unknown command {other}. Try --help.")),
    }
    Ok(())
}

struct Parsed<'a> {
    command: String,
    positionals: Vec<&'a str>,
    flags: Vec<(&'a str, Option<&'a str>)>,
}

impl<'a> Parsed<'a> {
    fn from_args(args: &'a [String]) -> Result<Self, String> {
        let mut command = None;
        let mut positionals = Vec::new();
        let mut flags = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--data-dir" || a == "--notebook" || a == "--title" || a == "--body" || a == "--tag" {
                let value = args.get(i + 1).map(String::as_str).ok_or_else(|| format!("Need a value after {a}."))?;
                flags.push((a, Some(value)));
                i += 2;
                continue;
            }
            if a == "--trash" || a == "--pinned" {
                flags.push((a, None));
                i += 1;
                continue;
            }
            if a.starts_with('-') {
                return Err(format!("Unknown option {a}. Try --help."));
            }
            if command.is_none() && COMMANDS.contains(&a) {
                command = Some(a.to_string());
            } else {
                positionals.push(a);
            }
            i += 1;
        }
        Ok(Self { command: command.ok_or_else(|| "No command given. Try --help.".to_string())?, positionals, flags })
    }

    fn need_pos(&self, i: usize, name: &str) -> Result<&str, String> {
        self.positionals.get(i).copied().ok_or_else(|| format!("Need {name}."))
    }

    fn flag(&self, name: &str) -> Option<&str> {
        self.flags.iter().find(|(k, _)| *k == name).and_then(|(_, v)| *v)
    }

    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(k, _)| *k == name)
    }
}

fn parse_id(s: &str) -> Result<i64, String> {
    s.parse().map_err(|_| format!("'{s}' is not an id."))
}

fn print_notes(store: &Store, filter: &ListFilter) -> Result<(), String> {
    for note in store.list_notes(filter).map_err(|e| e.to_string())? {
        let pin = if note.pinned { "*" } else { " " };
        println!("{pin}{}\t{}\t{}\t{}", note.id, note.updated_at, note.title, note.tags.join(","));
    }
    Ok(())
}
