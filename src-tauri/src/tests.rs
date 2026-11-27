use std::path::PathBuf;

use serde_json::{Value, json};
use tauri::test::{MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::{App, WebviewWindow};
use wb_core::Clock;

struct FixedClock;

impl Clock for FixedClock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_123
    }
}

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wb-ipc-{}-{nonce}-{sequence}", std::process::id()));
        Self { dir }
    }

    fn app(&self) -> App<MockRuntime> {
        let mut app =
            super::application(mock_builder(), Some(self.dir.clone()), Box::new(FixedClock))
                .build(mock_context(noop_assets()))
                .unwrap();
        // A single mock iteration runs Tauri setup; it does not enter a GUI event loop.
        #[allow(deprecated)]
        app.run_iteration(|_, _| {});
        app
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn webview(app: &App<MockRuntime>) -> WebviewWindow<MockRuntime> {
    tauri::WebviewWindowBuilder::new(app, "main", Default::default())
        .build()
        .unwrap()
}

fn call(webview: &WebviewWindow<MockRuntime>, command: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        webview,
        tauri::webview::InvokeRequest {
            cmd: command.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.into(),
        },
    )
    .map(|response| response.deserialize().unwrap())
}

#[test]
fn knowledge_roundtrip_uses_only_the_native_selection_and_relative_sources() {
    use tauri::Manager;
    let fixture = Fixture::new();
    let root = fixture.dir.join("Fixture notes");
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("release.md");
    let note = "# Release\n## Decisions\nAção de lançamento\n";
    std::fs::write(&path, note).unwrap();
    let app = fixture.app();
    let window = webview(&app);
    let a = create(&window)["id"].as_str().unwrap().to_owned();
    let b = create(&window)["id"].as_str().unwrap().to_owned();
    let knowledge = app.state::<super::commands::Knowledge>();
    *knowledge.selection.lock().unwrap() = Some(root.clone());
    let call_a = |cmd| call(&window, cmd, json!({"id": a}));
    assert_eq!(
        call(
            &window,
            "link_knowledge_folder",
            json!({"id": a, "path": root})
        ),
        Err(json!({"code":"validation"}))
    );
    assert_eq!(
        call_a("knowledge_status").unwrap(),
        json!({"kind":"unlinked"})
    );
    assert_eq!(
        call_a("link_knowledge_folder").unwrap(),
        json!({"kind":"not_indexed","folderName":"Fixture notes"})
    );
    assert_eq!(call_a("link_knowledge_folder").unwrap(), Value::Null);
    assert_eq!(call_a("knowledge_status").unwrap()["kind"], "not_indexed");
    let status = call_a("reindex_knowledge").unwrap();
    assert_eq!(status["kind"], "ready");
    assert!(status["indexedAt"].as_i64().unwrap() > 0);
    assert_eq!(status["noteCount"], 1);
    assert_eq!(status["skippedCount"], 0);
    let result = call(&window, "search_knowledge", json!({"id": a,"query":"acao"})).unwrap();
    let hit = &result.as_array().unwrap()[0];
    assert_eq!(hit["relativePath"], "release.md");
    assert_eq!(hit["heading"], "Decisions");
    assert!(!result.to_string().contains(root.to_str().unwrap()));
    let note_id = &hit["id"];
    assert_eq!(
        call(
            &window,
            "read_knowledge_note",
            json!({"id":b,"noteId":note_id})
        ),
        Err(json!({"code":"not_found"}))
    );
    assert_eq!(
        call(
            &window,
            "read_knowledge_note",
            json!({"id":a,"noteId":note_id})
        )
        .unwrap()["text"],
        note
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), note);
    std::fs::write(&path, "# Updated release\n").unwrap();
    assert_eq!(
        call(
            &window,
            "read_knowledge_note",
            json!({"id":a,"noteId":note_id})
        ),
        Err(json!({"code":"source_changed"}))
    );
    assert_eq!(
        call_a("unlink_knowledge_folder").unwrap(),
        json!({"kind":"unlinked"})
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# Updated release\n"
    );
}

fn create(webview: &WebviewWindow<MockRuntime>) -> Value {
    call(
        webview,
        "create_project",
        json!({"input": {"name": "  Alpha  ", "status": "active", "nextStep": null, "blocker": null}}),
    )
    .unwrap()
}

#[test]
fn project_activity_and_selection_survive_reopening_via_ipc() {
    let fx = Fixture::new();
    let (id, saved_project, saved_events, saved_state) = {
        let app = fx.app();
        let webview = webview(&app);
        let project = create(&webview);
        let id = project["id"].as_str().unwrap().to_owned();
        call(&webview, "update_project", json!({"id": id, "patch": {"status": "paused", "nextStep": "Keep", "blocker": "Waiting"}})).unwrap();
        let checkpoint = call(
            &webview,
            "add_checkpoint",
            json!({"projectId": id, "text": "First", "nextStep": "Wire IPC"}),
        )
        .unwrap();
        assert_eq!(checkpoint["lastCheckpointAt"], 1_700_000_000_123_i64);
        assert_eq!(checkpoint["nextStep"], "Wire IPC");
        assert_eq!(checkpoint["blocked"], true);
        call(
            &webview,
            "add_checkpoint",
            json!({"projectId": id, "text": "Second"}),
        )
        .unwrap();
        let detail = call(&webview, "get_project", json!({"id": id})).unwrap();
        assert_eq!(
            detail["lastCheckpoint"],
            json!({"id": "3", "text": "Second", "createdAt": 1_700_000_000_123_i64})
        );
        assert_eq!(detail["nextStep"], "Wire IPC");
        let events = call(&webview, "list_events", json!({"projectId": id})).unwrap();
        assert_eq!(
            events,
            json!([
                {"id": "3", "projectId": id, "kind": "checkpoint", "text": "Second", "createdAt": 1_700_000_000_123_i64},
                {"id": "2", "projectId": id, "kind": "checkpoint", "text": "First", "createdAt": 1_700_000_000_123_i64},
                {"id": "1", "projectId": id, "kind": "status_changed", "from": "active", "to": "paused", "createdAt": 1_700_000_000_123_i64}
            ])
        );
        let state = json!({"view": "projects", "selectedProjectId": id, "tab": "knowledge"});
        assert_eq!(
            call(&webview, "set_ui_state", json!({"state": state})),
            Ok(Value::Null)
        );
        (id, detail, events, state)
    };
    let app = fx.app();
    let webview = webview(&app);
    assert_eq!(
        call(&webview, "get_project", json!({"id": id})),
        Ok(saved_project)
    );
    assert_eq!(
        call(&webview, "list_events", json!({"projectId": id})),
        Ok(saved_events)
    );
    assert_eq!(call(&webview, "get_ui_state", json!({})), Ok(saved_state));
    let projects = call(&webview, "list_projects", json!({"archived": false})).unwrap();
    assert_eq!(projects.as_array().unwrap().len(), 1);
    assert_eq!(projects[0]["id"], id);
    assert_eq!(projects[0]["lastCheckpointAt"], 1_700_000_000_123_i64);
    assert_eq!(
        call(&webview, "list_projects", json!({"archived": true})),
        Ok(json!([]))
    );
}

#[test]
fn nullable_patch_text_clears_while_omitted_fields_are_preserved() {
    let fx = Fixture::new();
    let app = fx.app();
    let webview = webview(&app);
    let project = create(&webview);
    let id = &project["id"];
    call(
        &webview,
        "update_project",
        json!({"id": id, "patch": {"nextStep": "Keep", "blocker": "Waiting"}}),
    )
    .unwrap();
    let cleared = call(
        &webview,
        "update_project",
        json!({"id": id, "patch": {"blocker": null}}),
    )
    .unwrap();
    assert_eq!(cleared["blocker"], "");
    assert_eq!(cleared["blocked"], false);
    assert_eq!(cleared["nextStep"], "Keep");
    let cleared = call(
        &webview,
        "update_project",
        json!({"id": id, "patch": {"nextStep": null}}),
    )
    .unwrap();
    assert_eq!(cleared["nextStep"], "");
    assert_eq!(cleared["name"], "Alpha");
}

#[test]
fn malformed_requests_return_only_validation_without_writing() {
    let fx = Fixture::new();
    let app = fx.app();
    let webview = webview(&app);
    let project = create(&webview);
    let id = &project["id"];
    for (command, args) in [
        (
            "create_project",
            json!({"input": {"name": "secret", "status": "secret"}}),
        ),
        (
            "create_project",
            json!({"input": {"name": "", "status": "active"}}),
        ),
        (
            "create_project",
            json!({"input": {"name": "X", "status": "active", "path": "secret"}}),
        ),
        ("list_projects", json!({"archived": "secret"})),
        ("get_project", json!({"id": 42})),
        ("update_project", json!({"id": id, "patch": {"name": null}})),
        (
            "update_project",
            json!({"id": id, "patch": {"status": null}}),
        ),
        (
            "update_project",
            json!({"id": id, "patch": {"archived": null}}),
        ),
        (
            "update_project",
            json!({"id": id, "patch": {"nextStep": 42}}),
        ),
        (
            "add_checkpoint",
            json!({"projectId": id, "text": "secret", "nextStep": 42}),
        ),
        ("add_checkpoint", json!({"projectId": id, "text": "  "})),
        ("list_events", json!({"project_id": id})),
        (
            "set_ui_state",
            json!({"state": {"view": "secret", "tab": "activity"}}),
        ),
    ] {
        assert_eq!(
            call(&webview, command, args.clone()),
            Err(json!({"code": "validation"})),
            "{command}: {args}"
        );
    }
    assert_eq!(
        call(&webview, "list_projects", json!({"archived": false})),
        Ok(json!([project]))
    );
    assert_eq!(
        call(&webview, "list_events", json!({"projectId": id})),
        Ok(json!([]))
    );
}

#[test]
fn archived_selection_falls_back_to_dashboard_and_restores_via_the_archive_filter() {
    let fx = Fixture::new();
    let app = fx.app();
    let webview = webview(&app);
    assert!(fx.dir.join("workbench.sqlite3").is_file());
    assert_eq!(
        call(&webview, "get_ui_state", json!({})),
        Ok(json!({"view": "dashboard", "selectedProjectId": null, "tab": "activity"}))
    );
    let project = create(&webview);
    let id = &project["id"];
    assert_eq!(
        call(&webview, "get_project", json!({"id": id})).unwrap()["lastCheckpoint"],
        Value::Null
    );
    call(
        &webview,
        "set_ui_state",
        json!({"state": {"view": "projects", "selectedProjectId": id, "tab": "knowledge"}}),
    )
    .unwrap();
    let archived = call(
        &webview,
        "update_project",
        json!({"id": id, "patch": {"archived": true}}),
    )
    .unwrap();
    assert_eq!(
        call(&webview, "list_projects", json!({"archived": false})),
        Ok(json!([]))
    );
    assert_eq!(
        call(&webview, "list_projects", json!({"archived": true})),
        Ok(json!([archived]))
    );
    assert_eq!(
        call(&webview, "get_ui_state", json!({})),
        Ok(json!({"view": "dashboard", "selectedProjectId": null, "tab": "knowledge"}))
    );
    let restored = call(
        &webview,
        "update_project",
        json!({"id": id, "patch": {"archived": false}}),
    )
    .unwrap();
    assert_eq!(
        call(&webview, "list_projects", json!({"archived": false})),
        Ok(json!([restored]))
    );
}

#[test]
fn missing_ids_return_only_not_found() {
    let fx = Fixture::new();
    let app = fx.app();
    let webview = webview(&app);
    for (command, args) in [
        ("get_project", json!({"id": "missing"})),
        (
            "update_project",
            json!({"id": "missing", "patch": {"name": "X"}}),
        ),
        (
            "add_checkpoint",
            json!({"projectId": "missing", "text": "X"}),
        ),
        ("list_events", json!({"projectId": "missing"})),
        (
            "set_ui_state",
            json!({"state": {"view": "projects", "selectedProjectId": "missing", "tab": "activity"}}),
        ),
    ] {
        assert_eq!(
            call(&webview, command, args),
            Err(json!({"code": "not_found"})),
            "{command}"
        );
    }
}

#[test]
fn event_storage_failure_rolls_back_checkpoint_and_status_over_ipc() {
    let fx = Fixture::new();
    let app = fx.app();
    let webview = webview(&app);
    let project = create(&webview);
    let id = &project["id"];
    let before = call(&webview, "get_project", json!({"id": id})).unwrap();
    let raw = rusqlite::Connection::open(fx.dir.join("workbench.sqlite3")).unwrap();
    raw.execute_batch("CREATE TRIGGER reject_event BEFORE INSERT ON events BEGIN SELECT RAISE(ABORT, 'private SQL detail'); END;").unwrap();
    for (command, args) in [
        (
            "add_checkpoint",
            json!({"projectId": id, "text": "Not saved", "nextStep": "Changed"}),
        ),
        (
            "update_project",
            json!({"id": id, "patch": {"name": "Changed", "status": "done"}}),
        ),
    ] {
        assert_eq!(
            call(&webview, command, args),
            Err(json!({"code": "storage"})),
            "{command}"
        );
        assert_eq!(
            call(&webview, "get_project", json!({"id": id})),
            Ok(before.clone())
        );
        assert_eq!(
            call(&webview, "list_events", json!({"projectId": id})),
            Ok(json!([]))
        );
    }
}

#[test]
fn poisoned_database_mutex_returns_only_storage() {
    use tauri::Manager;
    let fx = Fixture::new();
    let app = fx.app();
    let handle = app.handle().clone();
    assert!(
        std::thread::spawn(move || {
            let database = handle.state::<super::commands::Database>();
            let _guard = database.lock().unwrap();
            panic!("injected panic");
        })
        .join()
        .is_err()
    );
    let webview = webview(&app);
    assert_eq!(
        call(&webview, "list_projects", json!({"archived": false})),
        Err(json!({"code": "storage"}))
    );
}

#[test]
fn create_project_accepts_nullable_text_and_returns_the_ui_contract() {
    let fx = Fixture::new();
    let app = fx.app();
    let webview = webview(&app);
    let project = create(&webview);
    assert!(project["id"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(
        project,
        json!({
            "id": project["id"], "name": "Alpha", "status": "active", "archived": false,
            "nextStep": "", "blocker": "", "blocked": false,
            "createdAt": 1_700_000_000_123_i64, "updatedAt": 1_700_000_000_123_i64,
            "lastCheckpointAt": null
        })
    );
}
