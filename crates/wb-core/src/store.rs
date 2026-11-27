use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::error::{CoreError, Result};
use crate::model::{
    BLOCKER_MAX_CHARS, Event, EventPayload, LastCheckpoint, NEXT_STEP_MAX_CHARS, NewProject,
    Project, ProjectPatch, UiState, View, check_checkpoint_text, check_len, is_blocked, valid_name,
};

/// Source of timestamps, injectable so tests and demos run on a fixed clock.
pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch.
    fn now_millis(&self) -> i64;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_millis(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64)
    }
}

/// Schema steps; `PRAGMA user_version` stores how many have been applied.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE projects (
        id TEXT NOT NULL PRIMARY KEY,
        name TEXT NOT NULL,
        status TEXT NOT NULL CHECK (status IN ('active', 'paused', 'done')),
        archived INTEGER NOT NULL CHECK (archived IN (0, 1)),
        next_step TEXT NOT NULL,
        blocker TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE events (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        project_id TEXT NOT NULL REFERENCES projects (id),
        kind TEXT NOT NULL CHECK (kind IN ('checkpoint', 'status_changed')),
        text TEXT,
        from_status TEXT,
        to_status TEXT,
        created_at INTEGER NOT NULL
    ) STRICT;

    CREATE INDEX events_by_project_kind ON events (project_id, kind, id);

    CREATE TABLE ui_state (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        view TEXT NOT NULL CHECK (view IN ('dashboard', 'projects')),
        selected_project_id TEXT REFERENCES projects (id),
        tab TEXT NOT NULL CHECK (tab IN ('activity', 'knowledge'))
    ) STRICT;
",
    "
    CREATE TABLE knowledge_links (
        project_id TEXT PRIMARY KEY NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        link_id TEXT NOT NULL UNIQUE,
        canonical_root TEXT NOT NULL,
        root_dev INTEGER NOT NULL,
        root_ino INTEGER NOT NULL
    ) STRICT;
",
];

const PROJECT_SELECT: &str = "
    SELECT p.id, p.name, p.status, p.archived, p.next_step, p.blocker, p.created_at,
           p.updated_at, c.text, c.created_at
    FROM projects p
    LEFT JOIN events c ON c.id =
        (SELECT max(id) FROM events WHERE project_id = p.id AND kind = 'checkpoint')";

/// Single-connection store for one window; wrap it in a mutex to share it.
pub struct Store {
    pub(crate) conn: Connection,
    pub(crate) clock: Box<dyn Clock>,
    #[cfg(unix)]
    pub(crate) index_path: std::path::PathBuf,
}

impl Store {
    /// Opens or creates the database at `path` (creating parent directories) and migrates it.
    ///
    /// Returns [`CoreError::Storage`] when the file was written by a newer schema version.
    pub fn open(path: &Path, clock: Box<dyn Clock>) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut conn)?;
        Ok(Self {
            conn,
            clock,
            #[cfg(unix)]
            index_path: std::fs::canonicalize(path)?.with_file_name("workbench-knowledge.sqlite3"),
        })
    }

    /// Lists archived (`true`) or non-archived (`false`) projects: blocked first, then least
    /// recently updated, then Unicode-lowercased name, then ID.
    pub fn list_projects(&self, archived: bool) -> Result<Vec<Project>> {
        let mut stmt = self
            .conn
            .prepare(&format!("{PROJECT_SELECT} WHERE p.archived = ?1"))?;
        let mut projects = stmt
            .query_map([archived], project_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        projects.sort_by_cached_key(|p| {
            (
                !p.blocked,
                p.updated_at,
                p.name.to_lowercase(),
                p.id.clone(),
            )
        });
        Ok(projects)
    }

    /// Returns the project, archived or not.
    pub fn get_project(&self, id: &str) -> Result<Project> {
        fetch_project(&self.conn, id)
    }

    /// Creates a project; the name is stored trimmed. No activity event is recorded.
    pub fn create_project(&mut self, input: &NewProject) -> Result<Project> {
        let name = valid_name(&input.name)?;
        check_len(&input.next_step, NEXT_STEP_MAX_CHARS)?;
        check_len(&input.blocker, BLOCKER_MAX_CHARS)?;
        let now = self.clock.now_millis();
        let id: String = self.conn.query_row(
            "INSERT INTO projects
                (id, name, status, archived, next_step, blocker, created_at, updated_at)
             VALUES (lower(hex(randomblob(16))), ?1, ?2, 0, ?3, ?4, ?5, ?5)
             RETURNING id",
            params![name, input.status, input.next_step, input.blocker, now],
            |row| row.get(0),
        )?;
        fetch_project(&self.conn, &id)
    }

    /// Applies `patch` in one transaction; a status change also records a `statusChanged` event.
    ///
    /// A patch that changes nothing writes nothing and keeps `updated_at`.
    pub fn update_project(&mut self, id: &str, patch: &ProjectPatch) -> Result<Project> {
        let name = patch.name.as_deref().map(valid_name).transpose()?;
        if let Some(next_step) = &patch.next_step {
            check_len(next_step, NEXT_STEP_MAX_CHARS)?;
        }
        if let Some(blocker) = &patch.blocker {
            check_len(blocker, BLOCKER_MAX_CHARS)?;
        }
        let now = self.clock.now_millis();
        let tx = self.conn.transaction()?;
        let current = fetch_project(&tx, id)?;
        let mut next = current.clone();
        if let Some(name) = name {
            name.clone_into(&mut next.name);
        }
        next.status = patch.status.unwrap_or(current.status);
        next.archived = patch.archived.unwrap_or(current.archived);
        if let Some(next_step) = &patch.next_step {
            next_step.clone_into(&mut next.next_step);
        }
        if let Some(blocker) = &patch.blocker {
            blocker.clone_into(&mut next.blocker);
        }
        if next == current {
            return Ok(current);
        }
        tx.execute(
            "UPDATE projects
             SET name = ?2, status = ?3, archived = ?4, next_step = ?5, blocker = ?6,
                 updated_at = ?7
             WHERE id = ?1",
            params![
                id,
                next.name,
                next.status,
                next.archived,
                next.next_step,
                next.blocker,
                now
            ],
        )?;
        if next.status != current.status {
            tx.execute(
                "INSERT INTO events (project_id, kind, from_status, to_status, created_at)
                 VALUES (?1, 'status_changed', ?2, ?3, ?4)",
                params![id, current.status, next.status, now],
            )?;
        }
        let updated = fetch_project(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Records a checkpoint and, when `next_step` is `Some`, replaces the next step in the same
    /// transaction. Either both are saved or neither is.
    pub fn add_checkpoint(
        &mut self,
        project_id: &str,
        text: &str,
        next_step: Option<&str>,
    ) -> Result<Project> {
        check_checkpoint_text(text)?;
        if let Some(next_step) = next_step {
            check_len(next_step, NEXT_STEP_MAX_CHARS)?;
        }
        let now = self.clock.now_millis();
        let tx = self.conn.transaction()?;
        let updated = tx.execute(
            "UPDATE projects SET next_step = coalesce(?2, next_step), updated_at = ?3 WHERE id = ?1",
            params![project_id, next_step, now],
        )?;
        if updated == 0 {
            return Err(CoreError::NotFound);
        }
        tx.execute(
            "INSERT INTO events (project_id, kind, text, created_at)
             VALUES (?1, 'checkpoint', ?2, ?3)",
            params![project_id, text, now],
        )?;
        let project = fetch_project(&tx, project_id)?;
        tx.commit()?;
        Ok(project)
    }

    /// Returns the project's activity, newest first.
    pub fn list_events(&self, project_id: &str) -> Result<Vec<Event>> {
        ensure_project(&self.conn, project_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, kind, text, from_status, to_status, created_at
             FROM events WHERE project_id = ?1 ORDER BY id DESC",
        )?;
        let events = stmt
            .query_map([project_id], |row| {
                let payload = if row.get::<_, String>(2)? == "checkpoint" {
                    EventPayload::Checkpoint { text: row.get(3)? }
                } else {
                    EventPayload::StatusChanged {
                        from: row.get(4)?,
                        to: row.get(5)?,
                    }
                };
                Ok(Event {
                    id: row.get::<_, i64>(0)?.to_string(),
                    project_id: row.get(1)?,
                    created_at: row.get(6)?,
                    payload,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(events)
    }

    /// Returns the saved UI state, or the default (Dashboard, no selection, Activity).
    ///
    /// A selection that is archived or no longer exists falls back to the Dashboard with no
    /// selection; the tab is kept.
    pub fn get_ui_state(&self) -> Result<UiState> {
        let saved = self
            .conn
            .query_row(
                "SELECT u.view, u.selected_project_id, u.tab, p.archived
                 FROM ui_state u LEFT JOIN projects p ON p.id = u.selected_project_id
                 WHERE u.id = 1",
                [],
                |row| {
                    let state = UiState {
                        view: row.get(0)?,
                        selected_project_id: row.get(1)?,
                        tab: row.get(2)?,
                    };
                    Ok((state, row.get::<_, Option<bool>>(3)?))
                },
            )
            .optional()?;
        let Some((mut state, archived)) = saved else {
            return Ok(UiState::default());
        };
        if state.selected_project_id.is_some() && archived != Some(false) {
            state.view = View::Dashboard;
            state.selected_project_id = None;
        }
        Ok(state)
    }

    /// Saves the UI state; a selected project ID must exist (archived is accepted and resolved
    /// on read).
    pub fn set_ui_state(&mut self, state: &UiState) -> Result<()> {
        if let Some(id) = &state.selected_project_id {
            ensure_project(&self.conn, id)?;
        }
        self.conn.execute(
            "INSERT OR REPLACE INTO ui_state (id, view, selected_project_id, tab)
             VALUES (1, ?1, ?2, ?3)",
            params![state.view, state.selected_project_id, state.tab],
        )?;
        Ok(())
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let applied = usize::try_from(version).map_err(|_| CoreError::Storage)?;
    if applied > MIGRATIONS.len() {
        return Err(CoreError::Storage);
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(applied) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

fn fetch_project(conn: &Connection, id: &str) -> Result<Project> {
    conn.query_row(
        &format!("{PROJECT_SELECT} WHERE p.id = ?1"),
        [id],
        project_from_row,
    )
    .optional()?
    .ok_or(CoreError::NotFound)
}

fn ensure_project(conn: &Connection, id: &str) -> Result<()> {
    conn.query_row("SELECT 1 FROM projects WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .ok_or(CoreError::NotFound)
}

fn project_from_row(row: &Row<'_>) -> rusqlite::Result<Project> {
    let status = row.get(2)?;
    let blocker: String = row.get(5)?;
    let last_checkpoint = match row.get::<_, Option<String>>(8)? {
        Some(text) => Some(LastCheckpoint {
            text,
            created_at: row.get(9)?,
        }),
        None => None,
    };
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        status,
        archived: row.get(3)?,
        next_step: row.get(4)?,
        blocked: is_blocked(status, &blocker),
        blocker,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        last_checkpoint,
    })
}
