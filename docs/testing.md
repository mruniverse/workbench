# Testing

## One-command checks

```sh
npm test
npm run build
npm run tauri -- build --no-bundle
```

`npm test` performs TypeScript checks, Playwright browser journeys against the Vite dev server and deterministic fixture adapter, then Rust formatting, workspace tests and Clippy with warnings denied. The Tauri crate's command tests use a mock runtime and a temporary SQLite database.

## What the tests prove

- Rust store tests exercise migration, persistence after reopening, validation, project ordering, archive filtering, UI-state fallback and transaction rollback using a SQLite trigger that rejects an event insert.
- Playwright covers creation and editing, checkpoint handling, archive navigation, responsive layout and axe accessibility checks in Chromium. It tests the shared React UI with fixtures.
- Tauri command tests exercise IPC serialization, error shaping and the real core against temporary storage.

## What they do not prove

Playwright does not drive the native macOS WKWebView. The x86_64 macOS app needs a packaged GUI smoke test for project creation, checkpoint save and relaunch. Apple Silicon runtime behavior, minimum macOS runtime, folder-picker behavior for Markdown knowledge and any distribution/notarization path are separate unverified gates. A Universal Mach-O slice alone is not a runtime test.

## Updating test data

Use fictional project names and notes only. The fixture adapter has its own browser `localStorage` and must never import personal vault content or silently fall back to the desktop database. Keep timezone and sample dates deterministic so screenshots and assertions remain reproducible.

The staged-tree check is available as `npm run audit:public`. It intentionally requires a non-empty Git index, scans only staged paths/content and never prints suspected secret values. It is an extra guard, not a substitute for manually reviewing binary screenshots and history before publishing.
