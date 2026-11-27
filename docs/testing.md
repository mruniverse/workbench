# Testing

## One-command checks

```sh
npm test
npm run build
npm run tauri -- build --no-bundle
```

`npm test` performs TypeScript checks, Playwright browser journeys against the Vite dev server and deterministic fixture adapter, then Rust formatting, workspace tests and Clippy with warnings denied. The Tauri crate's command tests use a mock runtime and a temporary SQLite database.

Last recorded counts: 37 Playwright tests (including 4 Knowledge journeys) and 64 Rust tests: wb-core 55 (knowledge 6, knowledge_index 5, knowledge_query 3, paths 28, store 13) and Tauri IPC 9. Counts change as tests are added; rerun `npm test` for the current result.

## What the tests prove

- Rust store tests exercise migration, persistence after reopening, validation, project ordering, archive filtering, UI-state fallback and transaction rollback using a SQLite trigger that rejects an event insert.
- Playwright covers creation and editing, checkpoint handling, archive navigation, responsive layout and axe accessibility checks in Chromium. It tests the shared React UI with fixtures.
- Four Knowledge journeys use fixtures: reading a note as text with focus return and a changed or removed note; a failed reindex that keeps the previous index until Retry succeeds; a narrow layout with cancel and unlink; and isolation between projects.
- Rust tests cover the Knowledge path rules, indexing, query and store modules.
- Tauri command tests exercise IPC serialization, error shaping and the real core against temporary storage.

## What they do not prove

Playwright does not drive the native macOS WKWebView, and the Knowledge journeys run against the fixture port, not the native folder picker. The x86_64 Mac check covered project creation, checkpoint save, relaunch and the Knowledge flow (native folder picker, indexing, search, reading, relaunch, including a folder under `~/Documents`), but it was manual, not automated. Apple Silicon runtime behavior, minimum macOS runtime, external or network volumes, other macOS users and permission settings, and any distribution/notarization path are separate unverified gates. A Universal Mach-O slice alone is not a runtime test.

## Updating test data

Use fictional project names and notes only. The fixture adapter has its own browser `localStorage` and must never import personal vault content or silently fall back to the desktop database. Keep timezone and sample dates deterministic so screenshots and assertions remain reproducible.

The staged-tree check is available as `npm run audit:public`. It intentionally requires a non-empty Git index, scans only staged paths/content and never prints suspected secret values. It is an extra guard, not a substitute for manually reviewing binary screenshots and history before publishing.
