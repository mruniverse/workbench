use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use rusqlite::Connection;
use serde_json::json;
use wb_core::{
    Clock, CoreError, Event, EventPayload, LastCheckpoint, NewProject, Project, ProjectPatch,
    Status, Store, Tab, UiState, View,
};

struct TestClock(Arc<AtomicI64>);

impl Clock for TestClock {
    fn now_millis(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Temporary database directory removed on drop, with a clock shared by every opened store.
struct Fixture {
    dir: PathBuf,
    time: Arc<AtomicI64>,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("wb-core-{name}-{}-{nanos}", std::process::id()));
        Self {
            dir,
            time: Arc::new(AtomicI64::new(0)),
        }
    }

    /// Nested path so `Store::open` must create the parent directories.
    fn db_path(&self) -> PathBuf {
        self.dir.join("profile").join("workbench.sqlite3")
    }

    fn open(&self) -> Store {
        match Store::open(&self.db_path(), Box::new(TestClock(self.time.clone()))) {
            Ok(store) => store,
            Err(error) => panic!("open failed: {error}"),
        }
    }

    /// Second connection to the same file, used to inspect or sabotage the schema.
    fn raw(&self) -> Connection {
        Connection::open(self.db_path()).unwrap()
    }

    fn at(&self, millis: i64) -> &Self {
        self.time.store(millis, Ordering::SeqCst);
        self
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn new_project(name: &str) -> NewProject {
    NewProject {
        name: name.to_owned(),
        ..NewProject::default()
    }
}

fn names(projects: &[Project]) -> Vec<&str> {
    projects.iter().map(|p| p.name.as_str()).collect()
}

fn event_count(fx: &Fixture) -> i64 {
    fx.raw()
        .query_row("SELECT count(*) FROM events", [], |row| row.get(0))
        .unwrap()
}

fn install_failing_event_trigger(fx: &Fixture) {
    fx.raw()
        .execute_batch(
            "CREATE TRIGGER fail_event_insert BEFORE INSERT ON events
             BEGIN SELECT RAISE(ABORT, 'injected failure'); END;",
        )
        .unwrap();
}

#[test]
fn store_can_live_behind_a_mutex_shared_across_threads() {
    fn assert_send<T: Send>() {}
    assert_send::<Store>();
}

#[test]
fn reopening_the_database_restores_projects_events_and_ui_state() {
    let fx = Fixture::new("reopen");
    let (project, events, ui) = {
        let mut store = fx.at(1_000).open();
        let created = store
            .create_project(&NewProject {
                name: "Workbench".into(),
                next_step: "Write the schema".into(),
                ..NewProject::default()
            })
            .unwrap();
        fx.at(2_000);
        store
            .update_project(
                &created.id,
                &ProjectPatch {
                    status: Some(Status::Paused),
                    ..ProjectPatch::default()
                },
            )
            .unwrap();
        fx.at(3_000);
        store
            .add_checkpoint(&created.id, "Schema ready", Some("Wire IPC"))
            .unwrap();
        let ui = UiState {
            view: View::Projects,
            selected_project_id: Some(created.id.clone()),
            tab: Tab::Knowledge,
        };
        store.set_ui_state(&ui).unwrap();
        (
            store.get_project(&created.id).unwrap(),
            store.list_events(&created.id).unwrap(),
            ui,
        )
    };

    let store = fx.open();
    assert_eq!(store.get_project(&project.id).unwrap(), project);
    assert_eq!(store.list_events(&project.id).unwrap(), events);
    assert_eq!(store.get_ui_state().unwrap(), ui);
    assert_eq!(store.list_projects(false).unwrap(), vec![project.clone()]);

    assert_eq!(project.status, Status::Paused);
    assert_eq!(project.next_step, "Wire IPC");
    assert_eq!((project.created_at, project.updated_at), (1_000, 3_000));
    assert_eq!(
        project.last_checkpoint,
        Some(LastCheckpoint {
            text: "Schema ready".into(),
            created_at: 3_000
        })
    );
    let payloads: Vec<_> = events
        .iter()
        .map(|e| (e.created_at, e.payload.clone()))
        .collect();
    assert_eq!(
        payloads,
        vec![
            (
                3_000,
                EventPayload::Checkpoint {
                    text: "Schema ready".into()
                }
            ),
            (
                2_000,
                EventPayload::StatusChanged {
                    from: Status::Active,
                    to: Status::Paused
                }
            ),
        ]
    );
    let version: i64 = fx
        .raw()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 2);
}

#[test]
fn version_one_projects_upgrade_without_opening_the_derived_index() {
    let fx = Fixture::new("upgrade-knowledge");
    let mut store = fx.open();
    let project = store.create_project(&new_project("Atlas")).unwrap();
    store
        .add_checkpoint(&project.id, "Before migration", Some("Review sources"))
        .unwrap();
    drop(store);
    fx.raw()
        .execute_batch("DROP TABLE IF EXISTS knowledge_links; PRAGMA user_version = 1;")
        .unwrap();
    let index = fx.db_path().with_file_name("workbench-knowledge.sqlite3");
    std::fs::write(&index, b"not a database").unwrap();

    let mut reopened = fx.open();
    let migrated = reopened.get_project(&project.id).unwrap();
    assert_eq!(migrated.next_step, "Review sources");
    assert_eq!(migrated.last_checkpoint.unwrap().text, "Before migration");
    reopened
        .add_checkpoint(&project.id, "After migration", None)
        .unwrap();
    let rows: u32 = fx
        .raw()
        .query_row("SELECT count(*) FROM knowledge_links", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0);
    assert_eq!(std::fs::read(index).unwrap(), b"not a database");
}

#[test]
fn dashboard_orders_blocked_then_least_recently_updated_then_unicode_name_then_id() {
    let fx = Fixture::new("order");
    let mut store = fx.open();
    let mut create = |at: i64, name: &str, status: Status, blocker: &str| {
        fx.at(at);
        store
            .create_project(&NewProject {
                name: name.into(),
                status,
                blocker: blocker.into(),
                ..NewProject::default()
            })
            .unwrap()
    };
    create(100, "Recent blocked", Status::Active, "waiting for review");
    create(10, "Old blocked", Status::Paused, "no access");
    create(20, "Done with blocker", Status::Done, "ignored once done");
    create(30, "Blank blocker", Status::Active, " \n\t ");
    for name in ["beta", "Ébc", "Alpha", "éaa", "twin"] {
        create(40, name, Status::Active, "");
    }
    let twin_upper = create(40, "Twin", Status::Active, "");
    let touched = create(1, "Touched by checkpoint", Status::Active, "");
    let edited = create(2, "Touched by edit", Status::Active, "");
    let archived = create(0, "Archived blocked", Status::Active, "still blocked");

    fx.at(60);
    store.add_checkpoint(&touched.id, "progress", None).unwrap();
    fx.at(70);
    store
        .update_project(
            &edited.id,
            &ProjectPatch {
                next_step: Some("edited".into()),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    fx.at(80);
    store
        .update_project(
            &archived.id,
            &ProjectPatch {
                archived: Some(true),
                ..ProjectPatch::default()
            },
        )
        .unwrap();

    let dashboard = store.list_projects(false).unwrap();
    let twin_lower_id = &dashboard.iter().find(|p| p.name == "twin").unwrap().id;
    let twins = if *twin_lower_id < twin_upper.id {
        ["twin", "Twin"]
    } else {
        ["Twin", "twin"]
    };
    let mut expected = vec![
        "Old blocked",
        "Recent blocked",
        "Done with blocker",
        "Blank blocker",
    ];
    expected.extend(["Alpha", "beta"]);
    expected.extend(twins);
    expected.extend(["éaa", "Ébc", "Touched by checkpoint", "Touched by edit"]);
    assert_eq!(names(&dashboard), expected);

    let blocked: Vec<_> = dashboard
        .iter()
        .filter(|p| p.blocked)
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(blocked, ["Old blocked", "Recent blocked"]);
    assert_eq!(
        names(&store.list_projects(true).unwrap()),
        ["Archived blocked"]
    );

    fx.at(90);
    store
        .update_project(
            &archived.id,
            &ProjectPatch {
                archived: Some(false),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    assert!(store.list_projects(true).unwrap().is_empty());
    assert_eq!(
        names(&store.list_projects(false).unwrap())[..3],
        ["Old blocked", "Archived blocked", "Recent blocked"]
    );
}

#[test]
fn checkpoint_saves_next_step_and_event_together() {
    let fx = Fixture::new("checkpoint");
    let mut store = fx.at(1).open();
    let project = store
        .create_project(&NewProject {
            next_step: "first".into(),
            ..new_project("P")
        })
        .unwrap();

    fx.at(2);
    let kept = store.add_checkpoint(&project.id, "did A", None).unwrap();
    assert_eq!((kept.next_step.as_str(), kept.updated_at), ("first", 2));
    fx.at(3);
    let replaced = store
        .add_checkpoint(&project.id, "did B", Some("second"))
        .unwrap();
    assert_eq!(
        (replaced.next_step.as_str(), replaced.updated_at),
        ("second", 3)
    );
    assert_eq!(
        replaced.last_checkpoint,
        Some(LastCheckpoint {
            text: "did B".into(),
            created_at: 3
        })
    );
    fx.at(4);
    let cleared = store
        .add_checkpoint(&project.id, "did C", Some(""))
        .unwrap();
    assert_eq!(cleared.next_step, "");

    let texts: Vec<_> = store
        .list_events(&project.id)
        .unwrap()
        .into_iter()
        .map(|e| e.payload)
        .collect();
    assert_eq!(
        texts,
        ["did C", "did B", "did A"].map(|text| EventPayload::Checkpoint { text: text.into() })
    );
}

#[test]
fn checkpoint_failure_rolls_back_the_next_step_and_writes_no_event() {
    let fx = Fixture::new("checkpoint-rollback");
    let mut store = fx.at(1).open();
    let before = store
        .create_project(&NewProject {
            next_step: "keep me".into(),
            ..new_project("P")
        })
        .unwrap();
    install_failing_event_trigger(&fx);

    fx.at(2);
    assert_eq!(
        store.add_checkpoint(&before.id, "lost", Some("changed")),
        Err(CoreError::Storage)
    );
    assert_eq!(store.get_project(&before.id).unwrap(), before);
    assert!(store.list_events(&before.id).unwrap().is_empty());
    drop(store);

    let mut store = fx.open();
    assert_eq!(store.get_project(&before.id).unwrap(), before);
    assert_eq!(event_count(&fx), 0);

    fx.raw()
        .execute_batch("DROP TRIGGER fail_event_insert")
        .unwrap();
    let saved = store
        .add_checkpoint(&before.id, "saved", Some("changed"))
        .unwrap();
    assert_eq!(saved.next_step, "changed");
}

#[test]
fn status_change_failure_rolls_back_the_whole_edit() {
    let fx = Fixture::new("status-rollback");
    let mut store = fx.at(1).open();
    let before = store.create_project(&new_project("Original")).unwrap();
    install_failing_event_trigger(&fx);

    fx.at(2);
    let edit = ProjectPatch {
        name: Some("Renamed".into()),
        status: Some(Status::Done),
        blocker: Some("blocked".into()),
        ..ProjectPatch::default()
    };
    assert_eq!(
        store.update_project(&before.id, &edit),
        Err(CoreError::Storage)
    );
    assert_eq!(store.get_project(&before.id).unwrap(), before);
    assert_eq!(event_count(&fx), 0);

    // Edits without a status change insert no event, so the trigger does not fire.
    let renamed = store
        .update_project(
            &before.id,
            &ProjectPatch {
                name: Some("Renamed".into()),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    assert_eq!((renamed.name.as_str(), renamed.updated_at), ("Renamed", 2));
    drop(store);
    assert_eq!(fx.open().get_project(&before.id).unwrap(), renamed);
}

#[test]
fn edits_bump_updated_at_only_when_something_changes() {
    let fx = Fixture::new("edits");
    let mut store = fx.at(1).open();
    let project = store.create_project(&new_project("Same")).unwrap();

    fx.at(2);
    let unchanged = ProjectPatch {
        name: Some("  Same ".into()),
        status: Some(Status::Active),
        archived: Some(false),
        next_step: Some(String::new()),
        blocker: Some(String::new()),
    };
    assert_eq!(
        store.update_project(&project.id, &unchanged).unwrap(),
        project
    );
    assert_eq!(
        store
            .update_project(&project.id, &ProjectPatch::default())
            .unwrap(),
        project
    );

    fx.at(3);
    let archived = store
        .update_project(
            &project.id,
            &ProjectPatch {
                archived: Some(true),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    assert_eq!((archived.archived, archived.updated_at), (true, 3));
    assert!(store.list_events(&project.id).unwrap().is_empty());
}

#[test]
fn limits_count_unicode_characters_and_failures_write_nothing() {
    let fx = Fixture::new("limits");
    let mut store = fx.open();
    let rejected =
        |result: Result<Project, CoreError>| assert_eq!(result, Err(CoreError::Validation));

    let multibyte = store.create_project(&new_project(&"é".repeat(80))).unwrap();
    assert_eq!(multibyte.name.len(), 160);
    store
        .create_project(&new_project(&"😀".repeat(80)))
        .unwrap();
    let padded = store.create_project(&new_project("  Padded  ")).unwrap();
    assert_eq!(padded.name, "Padded");
    rejected(store.create_project(&new_project(&"é".repeat(81))));
    rejected(store.create_project(&new_project(" \n\t ")));

    let with = |next_step: String, blocker: String| NewProject {
        next_step,
        blocker,
        ..new_project("P")
    };
    store
        .create_project(&with("ç".repeat(500), "ç".repeat(500)))
        .unwrap();
    rejected(store.create_project(&with("ç".repeat(501), String::new())));
    rejected(store.create_project(&with(String::new(), "ç".repeat(501))));

    let id = &padded.id;
    for patch in [
        ProjectPatch {
            name: Some("é".repeat(81)),
            ..ProjectPatch::default()
        },
        ProjectPatch {
            name: Some("  ".into()),
            ..ProjectPatch::default()
        },
        ProjectPatch {
            next_step: Some("ç".repeat(501)),
            ..ProjectPatch::default()
        },
        ProjectPatch {
            blocker: Some("ç".repeat(501)),
            ..ProjectPatch::default()
        },
    ] {
        rejected(store.update_project(id, &patch));
    }

    store
        .add_checkpoint(id, &"ã".repeat(8000), Some(&"ç".repeat(500)))
        .unwrap();
    rejected(store.add_checkpoint(id, &"ã".repeat(8001), None));
    rejected(store.add_checkpoint(id, " \n ", None));
    rejected(store.add_checkpoint(id, "ok", Some(&"ç".repeat(501))));

    assert_eq!(store.list_projects(false).unwrap().len(), 4);
    assert_eq!(event_count(&fx), 1);
    assert_eq!(store.get_project(id).unwrap().name, "Padded");
}

#[test]
fn unknown_project_ids_return_not_found() {
    let fx = Fixture::new("not-found");
    let mut store = fx.open();
    let rename = ProjectPatch {
        name: Some("x".into()),
        ..ProjectPatch::default()
    };
    let select = UiState {
        selected_project_id: Some("missing".into()),
        ..UiState::default()
    };

    assert_eq!(store.get_project("missing"), Err(CoreError::NotFound));
    assert_eq!(
        store.update_project("missing", &rename),
        Err(CoreError::NotFound)
    );
    assert_eq!(
        store.add_checkpoint("missing", "text", Some("next")),
        Err(CoreError::NotFound)
    );
    assert_eq!(store.list_events("missing"), Err(CoreError::NotFound));
    assert_eq!(store.set_ui_state(&select), Err(CoreError::NotFound));
    assert_eq!(event_count(&fx), 0);
    assert_eq!(store.get_ui_state().unwrap(), UiState::default());
}

#[test]
fn ui_state_restores_selection_and_falls_back_to_dashboard_when_archived_or_missing() {
    let fx = Fixture::new("ui-state");
    let mut store = fx.open();
    assert_eq!(
        store.get_ui_state().unwrap(),
        UiState {
            view: View::Dashboard,
            selected_project_id: None,
            tab: Tab::Activity
        }
    );
    let project = store.create_project(&new_project("P")).unwrap();
    let selected = UiState {
        view: View::Projects,
        selected_project_id: Some(project.id.clone()),
        tab: Tab::Knowledge,
    };
    let fallback = UiState {
        view: View::Dashboard,
        selected_project_id: None,
        tab: Tab::Knowledge,
    };

    store.set_ui_state(&selected).unwrap();
    drop(store);
    let mut store = fx.open();
    assert_eq!(store.get_ui_state().unwrap(), selected);

    let unselected = UiState {
        selected_project_id: None,
        ..selected.clone()
    };
    store.set_ui_state(&unselected).unwrap();
    assert_eq!(store.get_ui_state().unwrap(), unselected);

    store.set_ui_state(&selected).unwrap();
    store
        .update_project(
            &project.id,
            &ProjectPatch {
                archived: Some(true),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    assert_eq!(store.get_ui_state().unwrap(), fallback);
    drop(store);
    assert_eq!(fx.open().get_ui_state().unwrap(), fallback);

    // Only a connection with foreign keys disabled can leave a dangling selection behind.
    let raw = fx.raw();
    raw.pragma_update(None, "foreign_keys", false).unwrap();
    raw.execute(
        "UPDATE ui_state SET view = 'projects', selected_project_id = 'ghost'",
        [],
    )
    .unwrap();
    drop(raw);
    assert_eq!(fx.open().get_ui_state().unwrap(), fallback);
}

#[test]
fn opening_a_database_from_a_newer_schema_fails_with_storage() {
    let fx = Fixture::new("newer-schema");
    drop(fx.open());
    fx.raw().pragma_update(None, "user_version", 3).unwrap();
    assert_eq!(
        Store::open(&fx.db_path(), Box::new(TestClock(fx.time.clone()))).err(),
        Some(CoreError::Storage)
    );
}

#[test]
fn dto_json_uses_camel_case_lowercase_enums_epoch_millis_and_string_ids() {
    let fx = Fixture::new("json");
    let mut store = fx.at(1_700_000_000_123).open();
    let project = store
        .create_project(&NewProject {
            name: "Alpha".into(),
            status: Status::Paused,
            next_step: "n".into(),
            blocker: "b".into(),
        })
        .unwrap();
    let id = project.id.clone();
    assert_eq!(id.len(), 32);
    assert_eq!(
        serde_json::to_value(&project).unwrap(),
        json!({
            "id": id, "name": "Alpha", "status": "paused", "archived": false,
            "nextStep": "n", "blocker": "b", "blocked": true,
            "createdAt": 1_700_000_000_123_i64, "updatedAt": 1_700_000_000_123_i64,
            "lastCheckpoint": null
        })
    );

    fx.at(1_700_000_000_124);
    store
        .update_project(
            &id,
            &ProjectPatch {
                status: Some(Status::Done),
                ..ProjectPatch::default()
            },
        )
        .unwrap();
    fx.at(1_700_000_000_125);
    let project = store.add_checkpoint(&id, "cp", None).unwrap();
    assert_eq!(
        serde_json::to_value(&project).unwrap()["lastCheckpoint"],
        json!({ "text": "cp", "createdAt": 1_700_000_000_125_i64 })
    );
    let events: Vec<Event> = store.list_events(&id).unwrap();
    assert_eq!(
        serde_json::to_value(&events).unwrap(),
        json!([
            { "id": "2", "projectId": id, "createdAt": 1_700_000_000_125_i64,
              "kind": "checkpoint", "text": "cp" },
            { "id": "1", "projectId": id, "createdAt": 1_700_000_000_124_i64,
              "kind": "statusChanged", "from": "paused", "to": "done" }
        ])
    );

    let ui = UiState {
        view: View::Projects,
        selected_project_id: Some(id.clone()),
        tab: Tab::Knowledge,
    };
    assert_eq!(
        serde_json::to_value(&ui).unwrap(),
        json!({ "view": "projects", "selectedProjectId": id, "tab": "knowledge" })
    );
    assert_eq!(
        serde_json::to_value(UiState::default()).unwrap(),
        json!({ "view": "dashboard", "selectedProjectId": null, "tab": "activity" })
    );
    assert_eq!(
        serde_json::from_value::<UiState>(json!({ "view": "projects", "tab": "knowledge" }))
            .unwrap(),
        UiState {
            view: View::Projects,
            selected_project_id: None,
            tab: Tab::Knowledge
        }
    );

    for (error, code) in [
        (CoreError::Validation, "validation"),
        (CoreError::NotFound, "not_found"),
        (CoreError::Storage, "storage"),
    ] {
        assert_eq!(
            serde_json::to_value(error).unwrap(),
            json!({ "code": code })
        );
    }

    assert_eq!(
        serde_json::from_value::<NewProject>(json!({ "name": "X", "nextStep": "s" })).unwrap(),
        NewProject {
            name: "X".into(),
            status: Status::Active,
            next_step: "s".into(),
            blocker: String::new()
        }
    );
    assert_eq!(
        serde_json::from_value::<ProjectPatch>(json!({ "archived": true, "status": "done" }))
            .unwrap(),
        ProjectPatch {
            archived: Some(true),
            status: Some(Status::Done),
            ..ProjectPatch::default()
        }
    );
    assert!(
        serde_json::from_value::<NewProject>(json!({ "name": "X", "next_step": "s" })).is_err()
    );
    assert!(serde_json::from_value::<ProjectPatch>(json!({ "status": "Active" })).is_err());
    assert!(
        serde_json::from_value::<UiState>(json!({ "view": "overview", "tab": "activity" }))
            .is_err()
    );
}
