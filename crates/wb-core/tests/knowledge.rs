#![cfg(unix)]

use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};

use rusqlite::{Connection, params};
use wb_core::{CoreError, KnowledgeStatus, NewProject, ProjectPatch, Store, SystemClock};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "wb-knowledge-{}-{id}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn store(&self) -> Store {
        Store::open(&self.0.join("db/workbench.sqlite3"), Box::new(SystemClock)).unwrap()
    }
    fn index(&self) -> PathBuf {
        self.0.join("db/workbench-knowledge.sqlite3")
    }
    fn notes(&self, path: &str, text: &str) -> PathBuf {
        let folder = self.0.join(path);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("release.md"), text).unwrap();
        folder
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn project(store: &mut Store, name: &str) -> String {
    store
        .create_project(&NewProject {
            name: name.into(),
            ..NewProject::default()
        })
        .unwrap()
        .id
}

#[test]
fn linked_folders_survive_reopening_and_serve_only_the_current_project_and_generation() {
    let fixture = Fixture::new();
    let a_root = fixture.notes(
        "Atlas",
        "# Release notes\n## Checklist\nAção de lançamento\n",
    );
    let b_root = fixture.notes("Cedar", "# Other release\nAção diferente\n");
    let original = fs::read(a_root.join("release.md")).unwrap();
    let mut store = fixture.store();
    let a = project(&mut store, "Atlas");
    let b = project(&mut store, "Cedar");
    assert_eq!(
        store.knowledge_status(&a).unwrap(),
        KnowledgeStatus::Unlinked
    );
    assert!(matches!(
        store.link_knowledge_folder(&a, &a_root).unwrap(),
        KnowledgeStatus::NotIndexed { .. }
    ));
    store.link_knowledge_folder(&b, &b_root).unwrap();
    assert!(!fixture.index().exists());
    assert!(matches!(
        store.reindex_knowledge(&a).unwrap(),
        KnowledgeStatus::Ready { note_count: 1, .. }
    ));
    store.reindex_knowledge(&b).unwrap();
    drop(store);
    let mut store = fixture.store();
    let hits = store.search_knowledge(&a, "acao").unwrap();
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    assert_eq!(hit.title, "Release notes");
    assert_eq!(hit.heading.as_deref(), Some("Checklist"));
    assert_eq!(hit.relative_path, "release.md");
    assert_eq!(
        store
            .read_knowledge_note(&a, &hit.id)
            .unwrap()
            .text
            .as_bytes(),
        original
    );
    assert_eq!(
        store.read_knowledge_note(&b, &hit.id),
        Err(CoreError::NotFound)
    );
    assert_eq!(fs::read(a_root.join("release.md")).unwrap(), original);
    fs::write(a_root.join("release.md"), "# Release notes\nNew guidance").unwrap();
    assert_eq!(
        store.read_knowledge_note(&a, &hit.id),
        Err(CoreError::SourceChanged)
    );
    store.reindex_knowledge(&a).unwrap();
    assert_eq!(
        store.read_knowledge_note(&a, &hit.id),
        Err(CoreError::NotFound)
    );
    assert!(store.search_knowledge(&a, "acao").unwrap().is_empty());
    assert_eq!(
        store.search_knowledge(&b, "acao").unwrap()[0].title,
        "Other release"
    );
    fs::remove_file(a_root.join("release.md")).unwrap();
    let fresh = store.search_knowledge(&a, "guidance").unwrap().remove(0);
    assert_eq!(
        store.read_knowledge_note(&a, &fresh.id),
        Err(CoreError::SourceChanged)
    );
}

#[test]
fn failed_derived_cleanup_never_authorizes_old_notes_and_is_retried() {
    let fixture = Fixture::new();
    let a_root = fixture.notes("Atlas", "# Atlas\nLegacy");
    let replacement = fixture.notes("Replacement", "# New\nGuidance");
    let neighbor = fixture.notes("Neighbor", "# Neighbor\nLegacy");
    let mut store = fixture.store();
    let a = project(&mut store, "Atlas");
    let b = project(&mut store, "Neighbor");
    for (id, root) in [(&a, &a_root), (&b, &neighbor)] {
        store.link_knowledge_folder(id, root).unwrap();
        store.reindex_knowledge(id).unwrap();
    }
    let hit = store.search_knowledge(&a, "Legacy").unwrap().remove(0);
    let index = Connection::open(fixture.index()).unwrap();
    index.execute_batch("CREATE TRIGGER refuse_cleanup BEFORE DELETE ON index_runs BEGIN SELECT RAISE(ABORT, 'fixture'); END;").unwrap();
    assert!(matches!(
        store.link_knowledge_folder(&a, &replacement).unwrap(),
        KnowledgeStatus::NotIndexed { .. }
    ));
    drop(store);
    let mut store = fixture.store();
    assert!(matches!(
        store.knowledge_status(&a).unwrap(),
        KnowledgeStatus::NotIndexed { .. }
    ));
    assert!(store.search_knowledge(&a, "Legacy").unwrap().is_empty());
    assert_eq!(
        store.read_knowledge_note(&a, &hit.id),
        Err(CoreError::NotFound)
    );
    assert_eq!(
        index
            .query_row("SELECT count(*) FROM index_runs", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
    index.execute_batch("DROP TRIGGER refuse_cleanup").unwrap();
    store.knowledge_status(&a).unwrap();
    assert_eq!(
        index
            .query_row("SELECT count(*) FROM index_runs", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(store.search_knowledge(&b, "Legacy").unwrap().len(), 1);
    assert_eq!(
        store.unlink_knowledge_folder(&a).unwrap(),
        KnowledgeStatus::Unlinked
    );
}

#[test]
fn conflicting_or_unavailable_roots_never_expose_another_projects_cache() {
    let fixture = Fixture::new();
    let a_root = fixture.notes("Parent/Atlas", "# Atlas\nPrivate");
    let child = fixture.notes("Parent/Atlas/Child", "# Child");
    let neighbor = fixture.notes("Neighbor", "# Neighbor");
    let mut store = fixture.store();
    let a = project(&mut store, "Atlas");
    let b = project(&mut store, "Neighbor");
    store.link_knowledge_folder(&a, &a_root).unwrap();
    for overlapping in [&a_root, a_root.parent().unwrap(), &child] {
        assert_eq!(
            store.link_knowledge_folder(&b, overlapping),
            Err(CoreError::FolderConflict)
        );
    }
    store.reindex_knowledge(&a).unwrap();
    let hit = store.search_knowledge(&a, "Private").unwrap().remove(0);
    store
        .update_project(
            &a,
            &ProjectPatch {
                archived: Some(true),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    assert_eq!(
        store.unlink_knowledge_folder(&a),
        Err(CoreError::Validation)
    );
    assert_eq!(store.reindex_knowledge(&a), Err(CoreError::Validation));
    assert_eq!(
        store.link_knowledge_folder(&b, &a_root),
        Err(CoreError::FolderConflict)
    );
    fs::rename(&a_root, a_root.with_file_name("Moved")).unwrap();
    fixture.notes("Parent/Atlas", "# Replacement\nDifferent");
    assert!(matches!(
        store.knowledge_status(&a).unwrap(),
        KnowledgeStatus::Unavailable { .. }
    ));
    assert_eq!(
        store.search_knowledge(&a, "Private"),
        Err(CoreError::FolderUnavailable)
    );
    assert_eq!(
        store.read_knowledge_note(&a, &hit.id),
        Err(CoreError::FolderUnavailable)
    );
    assert_eq!(
        store.link_knowledge_folder(&b, &neighbor),
        Err(CoreError::FolderConflict)
    );
}

#[test]
fn a_busy_index_publish_does_not_hold_the_project_database() {
    let fixture = Fixture::new();
    let root = fixture.notes("Atlas", "# Atlas\nFirst");
    let mut store = fixture.store();
    let id = project(&mut store, "Atlas");
    store.link_knowledge_folder(&id, &root).unwrap();
    store.reindex_knowledge(&id).unwrap();
    // Another writer keeps the derived index locked while the reindex tries to publish.
    let blocker = Connection::open(fixture.index()).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let worker_id = id.clone();
    let worker = std::thread::spawn(move || store.reindex_knowledge(&worker_id));
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    let mut ui = fixture.store();
    ui.add_checkpoint(&id, "Saved while indexing", None)
        .unwrap();
    let waited = started.elapsed();
    blocker.execute_batch("COMMIT").unwrap();
    let published = worker.join().unwrap();
    assert!(
        waited < Duration::from_secs(2),
        "checkpoint waited {waited:?}"
    );
    assert!(
        matches!(published, Ok(KnowledgeStatus::Ready { note_count: 1, .. })),
        "{published:?}"
    );
}

#[test]
fn a_project_archived_during_a_staged_reindex_keeps_the_previous_generation() {
    let fixture = Fixture::new();
    let root = fixture.notes("Atlas", "# Atlas\nLegacy");
    let mut store = fixture.store();
    let id = project(&mut store, "Atlas");
    store.link_knowledge_folder(&id, &root).unwrap();
    store.reindex_knowledge(&id).unwrap();
    let status1 = store.knowledge_status(&id).unwrap();
    let hit1 = store.search_knowledge(&id, "Legacy").unwrap().remove(0);
    fs::write(root.join("release.md"), "# Atlas\nFresh").unwrap();
    // Hold the derived index so the reindex blocks inside stage, before the authority checks.
    let blocker = Connection::open(fixture.index()).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let worker_id = id.clone();
    let worker = std::thread::spawn(move || store.reindex_knowledge(&worker_id));
    std::thread::sleep(Duration::from_millis(300));
    let mut other = fixture.store();
    other
        .update_project(
            &id,
            &ProjectPatch {
                archived: Some(true),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    blocker.execute_batch("COMMIT").unwrap();
    assert_eq!(worker.join().unwrap(), Err(CoreError::Validation));
    let mut store = fixture.store();
    store
        .update_project(
            &id,
            &ProjectPatch {
                archived: Some(false),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    let hits = store.search_knowledge(&id, "Legacy").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, hit1.id);
    assert!(store.search_knowledge(&id, "Fresh").unwrap().is_empty());
    assert_eq!(store.knowledge_status(&id).unwrap(), status1);
    assert_eq!(
        store.read_knowledge_note(&id, &hit1.id),
        Err(CoreError::SourceChanged)
    );
}

#[test]
fn a_relink_during_a_staged_reindex_does_not_publish_for_the_old_link() {
    let fixture = Fixture::new();
    let root = fixture.notes("Atlas", "# Atlas\nLegacy");
    let mut store = fixture.store();
    let id = project(&mut store, "Atlas");
    store.link_knowledge_folder(&id, &root).unwrap();
    store.reindex_knowledge(&id).unwrap();
    let hit1 = store.search_knowledge(&id, "Legacy").unwrap().remove(0);
    fs::write(root.join("release.md"), "# Atlas\nFresh").unwrap();
    let db = Connection::open(fixture.0.join("db/workbench.sqlite3")).unwrap();
    let original: String = db
        .query_row(
            "SELECT link_id FROM knowledge_links WHERE project_id = ?1",
            params![id],
            |row| row.get(0),
        )
        .unwrap();
    // Hold the derived index so the reindex blocks inside stage, then swap the link underneath it.
    let blocker = Connection::open(fixture.index()).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let worker_id = id.clone();
    let worker = std::thread::spawn(move || store.reindex_knowledge(&worker_id));
    std::thread::sleep(Duration::from_millis(300));
    db.execute(
        "UPDATE knowledge_links SET link_id = 'replaced' WHERE project_id = ?1",
        params![id],
    )
    .unwrap();
    blocker.execute_batch("COMMIT").unwrap();
    assert_eq!(worker.join().unwrap(), Err(CoreError::NotFound));
    db.execute(
        "UPDATE knowledge_links SET link_id = ?2 WHERE project_id = ?1",
        params![id, original],
    )
    .unwrap();
    let store = fixture.store();
    let hits = store.search_knowledge(&id, "Legacy").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, hit1.id);
    assert!(store.search_knowledge(&id, "Fresh").unwrap().is_empty());
}
