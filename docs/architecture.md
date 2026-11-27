# Architecture

## Current runtime

```text
React + TypeScript UI
        │ WorkbenchPort
        ├── fixture adapter → deterministic browser tests
        └── Tauri adapter → narrow IPC commands
                                  │
                           Tauri command layer
                                  │ Mutex<Store>
                           Rust core (wb-core)
                                  │
                    SQLite in macOS app-data
```

The Rust core owns project validation, dashboard ordering, the activity model, SQLite migrations and transactional writes. The native layer constructs the database in Tauri's application-data directory and holds one `Store` behind a mutex for the single desktop window. The interface speaks in project IDs and typed DTOs; it does not receive a database path.

The `WorkbenchPort` keeps presentation independent from persistence. Its fixture adapter powers Vite/Playwright without invoking native commands. Its Tauri adapter decodes IPC payloads at runtime and turns malformed data into a stable storage error. The browser fixture is for test journeys, not a sync service or a connected-data web app.

## Data and transactions

- `projects` stores name, status, archive state, next step, blocker and timestamps.
- `events` stores checkpoints and status changes. A checkpoint and its optional next-step replacement are one SQLite transaction.
- `ui_state` stores the last view, selected project and tab.
- Projects and checkpoints stay in the main database. Knowledge indexing writes Markdown-derived FTS5 rows to a separate `workbench-knowledge.sqlite3` file. That file is derived data: deleting it loses only the index, and reindexing rebuilds it. A reindex writes a new generation in its own transaction and publishes it only if the project is still active and linked to the same folder. On failure the previous index stays and the UI offers Retry. Project and checkpoint edits keep working during a reindex.
- Schema evolution is tracked by SQLite `user_version`.

Projects are retained when archived; archive is not a hard delete. A missing or archived selected project falls back to the Dashboard. Dashboard sorting is calculated in the Rust core so browser and native clients share the same rule.

## Trust boundaries

- Tauri capability permissions are empty. The WebView has no general filesystem, shell, SQL or dialog permission.
- The content security policy restricts the WebView to bundled assets and Tauri IPC. Project data displayed by the UI is rendered as text.
- Knowledge indexing reads only the folder a project has linked, in read-only mode, and does not send project content to a service. There is no provider account, remote sync or telemetry integration.
- Note access uses one explicit folder root per project, chosen with the native picker; the path never comes from the WebView. Symlinks, hardlinks and non-UTF-8 files are skipped, and overlapping folders across projects are refused. Reads compare the file's SHA-256 hash with the one recorded at indexing, so a changed or removed note is reported instead of shown as stale text.
- A future MCP server should expose IDs, searches and source-backed reads through the same core, never raw unrestricted paths. Each MCP connection must opt into one project, remain read-only, and explain that its client can pass returned snippets to an external AI provider.

## Current limits and roadmap

Implemented: linked Markdown folders, explicit indexing, FTS5 lexical search and plain-text reading of notes. Not implemented: vector embeddings, a hybrid ranker, MCP transport, web-with-real-data, synchronization, file monitoring, PDF ingestion and in-app chat. Evaluate retrieval quality against a small fictional query set before choosing an embedding model or claiming improved recall.
