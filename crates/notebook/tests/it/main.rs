use notebook::{ListFilter, Store};
use std::fs;
use tempfile::tempdir;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempdir().expect("temp dir");
    let store = Store::open(dir.path()).expect("open store");
    (dir, store)
}

#[test]
fn notebooks_can_be_created_renamed_and_deleted() {
    let (_dir, mut store) = store();
    let first = store.list_notebooks().unwrap();
    assert_eq!(first.len(), 1);

    let work = store.create_notebook("Work").unwrap();
    store.rename_notebook(work.id, "Office").unwrap();
    let names: Vec<_> = store.list_notebooks().unwrap().into_iter().map(|n| n.name).collect();
    assert!(names.iter().any(|n| n == "Office"));

    let note = store.create_note(work.id, "Agenda", "Discuss the ledger").unwrap();
    store.delete_notebook(work.id).unwrap();
    let trashed = store.note(note.id).unwrap();
    assert!(trashed.trashed);
    assert!(store.list_notebooks().unwrap().iter().all(|n| n.id != work.id));
}

#[test]
fn last_notebook_cannot_be_deleted() {
    let (_dir, mut store) = store();
    let only = store.list_notebooks().unwrap()[0].id;
    let err = store.delete_notebook(only).unwrap_err();
    assert!(err.to_string().contains("at least one notebook"));
}

#[test]
fn notes_keep_created_and_updated_times_and_sort_by_updated() {
    let (_dir, mut store) = store();
    let nb = store.list_notebooks().unwrap()[0].id;
    let older = store.create_note(nb, "Older", "one").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let newer = store.create_note(nb, "Newer", "two").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    store.update_note(older.id, "Older", "one updated").unwrap();

    let listed = store.list_notes(&ListFilter::default()).unwrap();
    assert_eq!(listed[0].id, older.id);
    assert_eq!(listed[1].id, newer.id);
    assert!(!listed[0].created_at.is_empty());
    assert!(listed[0].updated_at >= listed[0].created_at);
}

#[test]
fn tags_filter_notes() {
    let (_dir, mut store) = store();
    let nb = store.list_notebooks().unwrap()[0].id;
    let a = store.create_note(nb, "Tax", "forms").unwrap();
    let b = store.create_note(nb, "Cake", "recipe").unwrap();
    store.add_tag(a.id, "money").unwrap();
    store.add_tag(b.id, "home").unwrap();

    let filtered = store.list_notes(&ListFilter { tag: Some("money".into()), ..ListFilter::default() }).unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, a.id);

    store.remove_tag(a.id, "money").unwrap();
    let filtered = store.list_notes(&ListFilter { tag: Some("money".into()), ..ListFilter::default() }).unwrap();
    assert!(filtered.is_empty());
}

#[test]
fn search_finds_title_and_body_across_notebooks() {
    let (_dir, mut store) = store();
    let home = store.list_notebooks().unwrap()[0].id;
    let work = store.create_notebook("Work").unwrap();
    store.create_note(home, "Shopping", "Buy oat milk").unwrap();
    store.create_note(work.id, "Standup", "Talk about milk prices").unwrap();
    store.create_note(work.id, "Other", "Nothing here").unwrap();

    let hits = store.list_notes(&ListFilter { query: Some("milk".into()), ..ListFilter::default() }).unwrap();
    assert_eq!(hits.len(), 2);
}

#[test]
fn pin_trash_and_restore() {
    let (_dir, mut store) = store();
    let nb = store.list_notebooks().unwrap()[0].id;
    let note = store.create_note(nb, "Keep", " body").unwrap();
    store.set_pinned(note.id, true).unwrap();
    let pinned = store.list_notes(&ListFilter { pinned_only: true, ..ListFilter::default() }).unwrap();
    assert_eq!(pinned.len(), 1);

    store.trash_note(note.id).unwrap();
    assert!(store.list_notes(&ListFilter::default()).unwrap().is_empty());
    let trash = store.list_notes(&ListFilter { trash: true, ..ListFilter::default() }).unwrap();
    assert_eq!(trash.len(), 1);

    store.restore_note(note.id).unwrap();
    let live = store.note(note.id).unwrap();
    assert!(!live.trashed);
    assert_eq!(store.list_notes(&ListFilter::default()).unwrap().len(), 1);
}

#[test]
fn attachments_are_copied_beside_the_database() {
    let (dir, mut store) = store();
    let nb = store.list_notebooks().unwrap()[0].id;
    let note = store.create_note(nb, "Scan", "see file").unwrap();
    let source = dir.path().join("receipt.txt");
    fs::write(&source, b"total 12").unwrap();

    let attached = store.add_attachment(note.id, &source).unwrap();
    let stored = store.attachment_path(&attached);
    assert!(stored.is_file());
    assert_eq!(fs::read(&stored).unwrap(), b"total 12");
    assert_eq!(store.list_attachments(note.id).unwrap().len(), 1);

    store.remove_attachment(attached.id).unwrap();
    assert!(!stored.is_file());
}

#[test]
fn search_does_not_return_trashed_notes() {
    let (_dir, mut store) = store();
    let nb = store.list_notebooks().unwrap()[0].id;
    let note = store.create_note(nb, "Secret plan", "hidden milk").unwrap();
    store.trash_note(note.id).unwrap();
    let hits = store.list_notes(&ListFilter { query: Some("milk".into()), ..ListFilter::default() }).unwrap();
    assert!(hits.is_empty());
}
