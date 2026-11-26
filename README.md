# Workbench

**A local-first macOS workspace for picking up projects where you left off.**

Workbench keeps a project's current status, next step and latest checkpoint together, so you can resume work without reconstructing the context from scratch. It is being built as a small, visual desktop companion for people who work across multiple projects and AI coding agents.

![Workbench project detail: sample project status, next step, blocker, latest checkpoint and activity timeline](docs/media/project-checkpoint.png)

*Real capture from the macOS app, using fictional sample data.*

## What works today

- Create and edit projects with Active, Paused or Done status.
- Record checkpoints together with an optional next step.
- Browse a project activity timeline and see its latest checkpoint.
- Archive projects and restore them from the Archived filter.
- Persist projects, checkpoints and the last-opened view in a local SQLite database.
- Search is not included in this first slice. The Knowledge tab is a placeholder; it does not read your notes yet.

This is an early, local prototype—not an AI chat app or a released RAG/MCP integration. Read-only MCP access and local hybrid retrieval are planned follow-on work, not current features.

## Runtime status

| Environment | Status |
|---|---|
| Current app, Intel x86_64, macOS 26.3.2 | App launched; project creation, checkpoint save and persistence after relaunch manually exercised |
| Current app, Universal binary | x86_64 + arm64 slices built; `lipo` and ad-hoc signature checks pass; only x86_64 runtime-tested |
| Current app, Apple Silicon arm64 | Not yet runtime-tested |
| Mach-O deployment metadata | x86_64 10.13, arm64 11.0; runtime at either floor is untested |

A build containing an arm64 slice is not evidence of runtime compatibility on Apple Silicon. No signed or notarized installer is provided.

## Build from source

Requirements: macOS, Node.js 26, and Rust 1.100.0 with the `x86_64-apple-darwin` and `aarch64-apple-darwin` targets. The Rust toolchain file pins these for reproducibility.

```sh
npm ci
npm run typecheck
npm run build
npm test
npm run tauri -- dev
```

`npm test` runs the browser journeys against a deterministic fictional-data adapter (stored per browser origin in `localStorage`), then the Rust workspace tests. It is separate from the desktop SQLite database. The web tests exercise the shared UI; they do not drive the native WKWebView. Packaged-app interaction requires a macOS smoke test.

## Data and privacy

The desktop app stores project metadata, checkpoints and view state in its application data directory. The current slice does not index or transmit project notes. No account, remote sync or AI provider is connected. The database is not encrypted by the app; rely on macOS account and disk security. There is no in-app backup/export yet. If/when an MCP client is added, Workbench will make project access opt-in and explain that the connected AI client can pass requested snippets to an external provider.

The public screenshot uses fictional sample content. Do not add private project notes, absolute home-directory paths, databases, credentials or real client data to public fixtures or media.

## Product direction

1. A dependable project dashboard and resumable checkpoints.
2. Explicitly linked, read-only Markdown knowledge with source-backed search.
3. A local, read-only MCP server over the same retrieval core, followed by evaluation of lexical, vector and hybrid search.
4. Optional web preview with fixtures; sync, iPhone and in-app chat remain separate future decisions.

## Architecture

React + TypeScript provide the desktop UI. Tauri 2 hosts it on macOS; a Rust core owns SQLite persistence and transactions. The UI talks through a narrow typed port, implemented by a native adapter and a fixture adapter for browser tests. The permission capability is empty; future filesystem access belongs in explicit, narrow Rust commands rather than unrestricted WebView APIs.

## Architecture and testing

See [`docs/architecture.md`](docs/architecture.md) for the data flow and trust boundaries, and [`docs/testing.md`](docs/testing.md) for test coverage and unverified gates.

## Tests

```sh
npm run typecheck
npm run build
npm run e2e
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The native adapter also has command-level tests with a mock Tauri runtime and temporary SQLite files. See [`docs/media/README.md`](docs/media/README.md) for the screenshot's sample-data provenance.
