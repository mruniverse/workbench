use rusqlite::{Connection, OptionalExtension, Result, params};

const SCHEMA: &str = "
    CREATE TABLE index_runs (
        project_id TEXT PRIMARY KEY NOT NULL,
        link_id TEXT NOT NULL,
        indexed_at INTEGER NOT NULL,
        note_count INTEGER NOT NULL,
        skipped_count INTEGER NOT NULL
    ) STRICT;
    CREATE VIRTUAL TABLE knowledge_notes USING fts5(
        id UNINDEXED, project_id UNINDEXED, link_id UNINDEXED, relative_path UNINDEXED,
        title, heading, body, sha256 UNINDEXED, tokenize = 'unicode61 remove_diacritics 2'
    );
    PRAGMA user_version = 1;";

/// Derived SQLite index. Folder authority is checked by the caller before consulting it.
pub(crate) struct Index(Connection);

pub(crate) struct IndexedNote {
    pub title: String,
    pub relative_path: String,
    pub heading: Option<String>,
    pub text: String,
    pub sha256: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct IndexHit {
    pub id: String,
    pub title: String,
    pub relative_path: String,
    pub heading: Option<String>,
    pub snippet: String,
}

pub(crate) struct IndexSummary {
    pub indexed_at: i64,
    pub note_count: u32,
    pub skipped_count: u32,
}

pub(crate) struct IndexSource {
    pub title: String,
    pub relative_path: String,
    pub sha256: String,
}

impl Index {
    pub fn from_connection(mut conn: Connection) -> Result<Self> {
        match conn.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))? {
            0 => {
                let tx = conn.transaction()?;
                tx.execute_batch(SCHEMA)?;
                tx.commit()?;
            }
            1 => {
                // Missing derived tables are a storage failure, not a successful empty index.
                conn.prepare("SELECT project_id, link_id, indexed_at, note_count, skipped_count FROM index_runs LIMIT 0")?;
                conn.prepare("SELECT id, title, relative_path, heading, body, sha256 FROM knowledge_notes LIMIT 0")?;
            }
            version => {
                return Err(rusqlite::Error::InvalidParameterName(format!(
                    "index schema {version}"
                )));
            }
        }
        Ok(Self(conn))
    }

    /// Publish the complete scanned snapshot or leave the former generation intact.
    #[cfg(test)]
    #[allow(dead_code)] // Used by the standalone index test module.
    pub fn replace(
        &mut self,
        project: &str,
        link: &str,
        at: i64,
        skipped: u32,
        notes: &[IndexedNote],
    ) -> Result<()> {
        self.stage(project, link, at, skipped, notes)?.commit()
    }

    /// Writes the new generation in an uncommitted transaction; dropping it keeps the old one.
    pub fn stage(
        &mut self,
        project: &str,
        link: &str,
        at: i64,
        skipped: u32,
        notes: &[IndexedNote],
    ) -> Result<rusqlite::Transaction<'_>> {
        let tx = self.0.transaction()?;
        tx.execute(
            "DELETE FROM knowledge_notes WHERE project_id = ?1",
            [project],
        )?;
        {
            let mut insert = tx.prepare("INSERT INTO knowledge_notes(id, project_id, link_id, relative_path, title, heading, body, sha256) VALUES (lower(hex(randomblob(16))), ?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
            for note in notes {
                insert.execute(params![
                    project,
                    link,
                    note.relative_path,
                    note.title,
                    note.heading,
                    note.text,
                    note.sha256
                ])?;
            }
        }
        tx.execute(
            "INSERT INTO index_runs (project_id, link_id, indexed_at, note_count, skipped_count)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(project_id) DO UPDATE SET
             link_id=excluded.link_id, indexed_at=excluded.indexed_at,
             note_count=excluded.note_count, skipped_count=excluded.skipped_count",
            params![project, link, at, notes.len(), skipped],
        )?;
        Ok(tx)
    }

    pub fn summary(&self, project: &str, link: &str) -> Result<Option<IndexSummary>> {
        self.0.query_row(
            "SELECT indexed_at, note_count, skipped_count FROM index_runs WHERE project_id = ?1 AND link_id = ?2",
            params![project, link],
            |row| Ok(IndexSummary { indexed_at: row.get(0)?, note_count: row.get(1)?, skipped_count: row.get(2)? }),
        ).optional()
    }

    pub fn search(&self, project: &str, link: &str, expression: &str) -> Result<Vec<IndexHit>> {
        let mut statement = self.0.prepare(
            "SELECT id, title, relative_path, heading, snippet(knowledge_notes, 6, '', '', ' … ', 24)
             FROM knowledge_notes WHERE project_id = ?1 AND link_id = ?2 AND knowledge_notes MATCH ?3
             ORDER BY bm25(knowledge_notes), relative_path COLLATE BINARY, id LIMIT 20",
        )?;
        statement
            .query_map(params![project, link, expression], |row| {
                let snippet: String = row.get(4)?;
                Ok(IndexHit {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    relative_path: row.get(2)?,
                    heading: row.get(3)?,
                    snippet: snippet.chars().take(600).collect(),
                })
            })?
            .collect()
    }

    /// Lookup provides metadata only; a reader must re-open and verify the original file.
    pub fn lookup(&self, project: &str, link: &str, id: &str) -> Result<Option<IndexSource>> {
        self.0.query_row(
            "SELECT title, relative_path, sha256 FROM knowledge_notes WHERE project_id = ?1 AND link_id = ?2 AND id = ?3",
            params![project, link, id],
            |row| Ok(IndexSource { title: row.get(0)?, relative_path: row.get(1)?, sha256: row.get(2)? }),
        ).optional()
    }

    /// Remove only generations no longer authorized by the current project link.
    pub fn cleanup_stale(&mut self, project: &str, active_link: Option<&str>) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "DELETE FROM knowledge_notes WHERE project_id = ?1 AND link_id IS NOT ?2",
            params![project, active_link],
        )?;
        tx.execute(
            "DELETE FROM index_runs WHERE project_id = ?1 AND link_id IS NOT ?2",
            params![project, active_link],
        )?;
        tx.commit()
    }

    #[cfg(test)]
    #[allow(dead_code)] // Used by the standalone SQLite integration test module.
    pub fn connection(&self) -> &Connection {
        &self.0
    }
}
