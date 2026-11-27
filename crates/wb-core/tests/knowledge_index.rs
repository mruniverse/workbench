#[path = "../src/knowledge_index.rs"]
mod knowledge_index;
#[path = "../src/knowledge_query.rs"]
mod knowledge_query;

use knowledge_index::{Index, IndexedNote};
use rusqlite::Connection;

fn note(path: &str, body: &str) -> IndexedNote {
    IndexedNote {
        title: path.into(),
        relative_path: path.into(),
        heading: None,
        text: body.into(),
        sha256: "fixture-digest".into(),
    }
}

fn search(index: &Index, project: &str, link: &str) -> Vec<knowledge_index::IndexHit> {
    let expression = knowledge_query::literal_match("acao").unwrap().unwrap();
    index.search(project, link, &expression).unwrap()
}

#[test]
fn a_reindex_and_foreign_ids_are_scoped_to_project_and_link() {
    let mut index = Index::from_connection(Connection::open_in_memory().unwrap()).unwrap();
    index
        .replace("atlas", "a1", 1, 0, &[note("a.md", "Ação")])
        .unwrap();
    index
        .replace("harbor", "h1", 2, 0, &[note("h.md", "Ação")])
        .unwrap();
    let old = search(&index, "atlas", "a1").pop().unwrap();
    let harbor = search(&index, "harbor", "h1").pop().unwrap();
    assert_eq!(old.relative_path, "a.md");
    assert!(index.lookup("atlas", "a1", &harbor.id).unwrap().is_none());
    assert!(search(&index, "atlas", "a2").is_empty());
    assert!(index.lookup("atlas", "a2", &old.id).unwrap().is_none());

    index
        .replace("atlas", "a2", 3, 1, &[note("b.md", "Ação revisada")])
        .unwrap();
    assert!(search(&index, "atlas", "a1").is_empty());
    assert!(index.lookup("atlas", "a2", &old.id).unwrap().is_none());
    assert_eq!(search(&index, "atlas", "a2")[0].relative_path, "b.md");
    assert_eq!(search(&index, "harbor", "h1"), [harbor]);
}

#[test]
fn the_project_predicate_is_independent_of_link_identity() {
    let mut index = Index::from_connection(Connection::open_in_memory().unwrap()).unwrap();
    index
        .replace("atlas", "shared", 1, 0, &[note("a.md", "Ação")])
        .unwrap();
    index
        .replace("harbor", "shared", 2, 0, &[note("h.md", "Ação")])
        .unwrap();
    let reports = search(&index, "atlas", "shared");
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].relative_path, "a.md");
    let foreign = search(&index, "harbor", "shared").pop().unwrap();
    assert!(
        index
            .lookup("atlas", "shared", &foreign.id)
            .unwrap()
            .is_none()
    );
}

#[test]
fn an_index_write_failure_preserves_the_previous_generation() {
    let mut index = Index::from_connection(Connection::open_in_memory().unwrap()).unwrap();
    index
        .replace("atlas", "a1", 1, 0, &[note("ok.md", "Ação original")])
        .unwrap();
    let original = search(&index, "atlas", "a1");
    index
        .connection()
        .execute_batch(
            "CREATE TRIGGER reject_publish BEFORE INSERT ON index_runs
         WHEN NEW.indexed_at = 2 BEGIN SELECT RAISE(ABORT, 'reject synthetic run'); END;",
        )
        .unwrap();

    assert!(
        index
            .replace("atlas", "a1", 2, 0, &[note("new.md", "Ação nova")])
            .is_err()
    );
    assert_eq!(search(&index, "atlas", "a1"), original);
    assert_eq!(index.summary("atlas", "a1").unwrap().unwrap().indexed_at, 1);
}

#[test]
fn an_empty_index_retains_metadata_and_scoped_cleanup_leaves_the_neighbor() {
    let mut index = Index::from_connection(Connection::open_in_memory().unwrap()).unwrap();
    index.replace("atlas", "a1", 3, 2, &[]).unwrap();
    index
        .replace("harbor", "h1", 1, 0, &[note("h.md", "Ação")])
        .unwrap();
    let summary = index.summary("atlas", "a1").unwrap().unwrap();
    assert_eq!(
        (
            summary.indexed_at,
            summary.note_count,
            summary.skipped_count
        ),
        (3, 0, 2)
    );
    index.cleanup_stale("atlas", Some("a1")).unwrap();
    assert!(index.summary("atlas", "a1").unwrap().is_some());
    index.cleanup_stale("atlas", None).unwrap();
    assert!(index.summary("atlas", "a1").unwrap().is_none());
    assert_eq!(search(&index, "harbor", "h1").len(), 1);
}

#[test]
fn search_is_bounded_and_lookup_has_the_relative_path_and_hash_only() {
    let mut index = Index::from_connection(Connection::open_in_memory().unwrap()).unwrap();
    let notes: Vec<_> = (0..25)
        .map(|i| note(&format!("notes/{i:02}.md"), "Ação com trecho de exemplo."))
        .collect();
    index.replace("atlas", "a1", 1, 0, &notes).unwrap();
    let hits = search(&index, "atlas", "a1");
    assert_eq!(hits.len(), 20);
    assert_eq!(hits[0].relative_path, "notes/00.md");
    assert!(hits[0].snippet.contains("Ação"));
    let source = index.lookup("atlas", "a1", &hits[0].id).unwrap().unwrap();
    assert_eq!(source.title, "notes/00.md");
    assert_eq!(source.relative_path, "notes/00.md");
    assert_eq!(source.sha256, "fixture-digest");
}
