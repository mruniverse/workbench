use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, TransactionBehavior, params};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::knowledge_index::{Index, IndexSummary, IndexedNote};
use crate::knowledge_query::literal_match;
use crate::paths::{Identity, PathError, Root};
use crate::{CoreError, Result, Store};

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum KnowledgeStatus {
    Unlinked,
    NotIndexed {
        folder_name: String,
    },
    Unavailable {
        folder_name: String,
    },
    Empty {
        folder_name: String,
        indexed_at: i64,
        note_count: u32,
        skipped_count: u32,
    },
    Ready {
        folder_name: String,
        indexed_at: i64,
        note_count: u32,
        skipped_count: u32,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeHit {
    pub id: String,
    pub title: String,
    pub relative_path: String,
    pub heading: Option<String>,
    pub snippet: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeNote {
    pub id: String,
    pub title: String,
    pub relative_path: String,
    pub text: String,
}

struct Link {
    id: String,
    path: PathBuf,
    identity: Identity,
}

impl Link {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            path: PathBuf::from(row.get::<_, String>(1)?),
            identity: Identity {
                dev: row.get::<_, i64>(2)? as u64,
                ino: row.get::<_, i64>(3)? as u64,
            },
        })
    }

    fn restore(&self) -> Result<Root> {
        Ok(Root::restore(&self.path, self.identity)?)
    }
}

impl From<PathError> for CoreError {
    fn from(value: PathError) -> Self {
        match value {
            PathError::Validation => Self::Validation,
            PathError::FolderUnavailable => Self::FolderUnavailable,
            PathError::SourceChanged => Self::SourceChanged,
            PathError::Storage => Self::Storage,
            PathError::IndexLimit => Self::IndexLimit,
        }
    }
}

impl Store {
    /// Returns the status of the current link without creating the derived database.
    pub fn knowledge_status(&self, project: &str) -> Result<KnowledgeStatus> {
        let Some(link) = self.knowledge_link(project, false)? else {
            self.cleanup(project, None);
            return Ok(KnowledgeStatus::Unlinked);
        };
        let folder_name = folder_name(&link.path)?;
        if let Err(error) = link.restore() {
            self.cleanup(project, Some(&link.id));
            return match error {
                CoreError::FolderUnavailable => Ok(KnowledgeStatus::Unavailable { folder_name }),
                other => Err(other),
            };
        }
        let index = self.index_for(project, &link.id, false)?;
        let summary = match index {
            Some(index) => index.summary(project, &link.id)?,
            None => None,
        };
        Ok(status(folder_name, summary))
    }

    /// Records a folder already selected in the native picker, then retires stale derived rows.
    pub fn link_knowledge_folder(
        &mut self,
        project: &str,
        selected: &Path,
    ) -> Result<KnowledgeStatus> {
        let root = Root::bind(selected)?;
        let path = root.canonical_path();
        let folder_name = folder_name(path)?;
        let text = path.to_str().ok_or(CoreError::Validation)?;
        let identity = root.identity();
        check_project(&self.conn, project, true)?;
        // Filesystem checks of other roots run before the write lock, so a slow volume cannot
        // block project edits; under the lock we only confirm that the checked set is current.
        let others = other_links(&self.conn, project)?;
        if !others.is_empty() {
            let ancestors = ancestor_ids(path).map_err(|_| CoreError::FolderConflict)?;
            for other in &others {
                if path.starts_with(&other.path)
                    || other.path.starts_with(path)
                    || ancestors.contains(&other.identity)
                {
                    return Err(CoreError::FolderConflict);
                }
                other.restore().map_err(|_| CoreError::FolderConflict)?;
                if ancestor_ids(&other.path)
                    .map_err(|_| CoreError::FolderConflict)?
                    .contains(&identity)
                {
                    return Err(CoreError::FolderConflict);
                }
            }
        }
        root.ensure_available()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_project(&tx, project, true)?;
        let current: Vec<String> = other_links(&tx, project)?
            .into_iter()
            .map(|link| link.id)
            .collect();
        if current != others.into_iter().map(|link| link.id).collect::<Vec<_>>() {
            return Err(CoreError::KnowledgeBusy);
        }
        let id: String = tx.query_row(
            "INSERT INTO knowledge_links (project_id, link_id, canonical_root, root_dev, root_ino)
             VALUES (?1, lower(hex(randomblob(16))), ?2, ?3, ?4)
             ON CONFLICT(project_id) DO UPDATE SET link_id=excluded.link_id, canonical_root=excluded.canonical_root,
             root_dev=excluded.root_dev, root_ino=excluded.root_ino RETURNING link_id",
            params![project, text, identity.dev as i64, identity.ino as i64], |row| row.get(0),
        )?;
        tx.commit()?;
        self.cleanup(project, Some(&id));
        Ok(KnowledgeStatus::NotIndexed { folder_name })
    }

    pub fn unlink_knowledge_folder(&mut self, project: &str) -> Result<KnowledgeStatus> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_project(&tx, project, true)?;
        tx.execute(
            "DELETE FROM knowledge_links WHERE project_id = ?1",
            [project],
        )?;
        tx.commit()?;
        self.cleanup(project, None);
        Ok(KnowledgeStatus::Unlinked)
    }

    pub fn reindex_knowledge(&mut self, project: &str) -> Result<KnowledgeStatus> {
        let link = self
            .knowledge_link(project, true)?
            .ok_or(CoreError::NotFound)?;
        let root = link.restore()?;
        let batch = root.scan()?;
        let skipped_count = batch.skipped_count as u32;
        let mut notes = Vec::with_capacity(batch.notes.len());
        for note in batch.notes {
            let (title, heading) = headings(&note.text, &note.relative_path);
            notes.push(IndexedNote {
                title,
                heading,
                relative_path: note.relative_path,
                sha256: hash(&note.text),
                text: note.text,
            });
        }
        let folder_name = folder_name(&link.path)?;
        let indexed_at = self.clock.now_millis();
        let mut index = open_index(&self.index_path, true)?.ok_or(CoreError::Storage)?;
        // The FTS write happens before the project database is locked, so project edits keep
        // working during a long reindex. Only the authority checks and the commit are serialized.
        let staged = index.stage(project, &link.id, indexed_at, skipped_count, &notes)?;
        root.ensure_available()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_project(&tx, project, true)?;
        let still_linked = tx
            .query_row(
                "SELECT 1 FROM knowledge_links WHERE project_id = ?1 AND link_id = ?2",
                params![project, link.id],
                |_| Ok(()),
            )
            .optional()?;
        if still_linked.is_none() {
            return Err(CoreError::NotFound);
        }
        staged.commit()?;
        tx.commit()?;
        Ok(status(
            folder_name,
            Some(IndexSummary {
                indexed_at,
                note_count: notes.len() as u32,
                skipped_count,
            }),
        ))
    }

    pub fn search_knowledge(&self, project: &str, query: &str) -> Result<Vec<KnowledgeHit>> {
        let link = self
            .knowledge_link(project, false)?
            .ok_or(CoreError::NotFound)?;
        let root = link.restore()?;
        let index = self.index_for(project, &link.id, false)?;
        let expression = literal_match(query).map_err(|_| CoreError::Validation)?;
        let (Some(index), Some(expression)) = (index, expression) else {
            return Ok(Vec::new());
        };
        let hits = index.search(project, &link.id, &expression)?;
        root.ensure_available()?;
        Ok(hits
            .into_iter()
            .map(|hit| KnowledgeHit {
                id: hit.id,
                title: hit.title,
                relative_path: hit.relative_path,
                heading: hit.heading,
                snippet: hit.snippet,
            })
            .collect())
    }

    pub fn read_knowledge_note(&self, project: &str, note_id: &str) -> Result<KnowledgeNote> {
        let link = self
            .knowledge_link(project, false)?
            .ok_or(CoreError::NotFound)?;
        let root = link.restore()?;
        let index = self
            .index_for(project, &link.id, false)?
            .ok_or(CoreError::NotFound)?;
        let source = index
            .lookup(project, &link.id, note_id)?
            .ok_or(CoreError::NotFound)?;
        let text = root.read(&source.relative_path)?;
        if hash(&text) != source.sha256 {
            return Err(CoreError::SourceChanged);
        }
        Ok(KnowledgeNote {
            id: note_id.to_owned(),
            title: source.title,
            relative_path: source.relative_path,
            text,
        })
    }

    fn knowledge_link(&self, project: &str, mutable: bool) -> Result<Option<Link>> {
        check_project(&self.conn, project, mutable)?;
        Ok(self.conn.query_row(
            "SELECT link_id, canonical_root, root_dev, root_ino FROM knowledge_links WHERE project_id = ?1",
            [project], Link::from_row,
        ).optional()?)
    }

    fn index_for(&self, project: &str, id: &str, create: bool) -> Result<Option<Index>> {
        let mut index = open_index(&self.index_path, create)?;
        if let Some(index) = &mut index {
            let _ = index.cleanup_stale(project, Some(id));
        }
        Ok(index)
    }

    fn cleanup(&self, project: &str, active: Option<&str>) {
        if let Ok(Some(mut index)) = open_index(&self.index_path, false) {
            let _ = index.cleanup_stale(project, active);
        }
    }
}

fn open_index(path: &Path, create: bool) -> Result<Option<Index>> {
    use std::io::ErrorKind;
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => (),
        Ok(_) => return Err(CoreError::Storage),
        Err(err) if err.kind() == ErrorKind::NotFound && !create => return Ok(None),
        Err(err) if err.kind() == ErrorKind::NotFound => (),
        Err(_) => return Err(CoreError::Storage),
    }
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    Ok(Some(Index::from_connection(Connection::open_with_flags(
        path, flags,
    )?)?))
}

fn other_links(conn: &Connection, project: &str) -> Result<Vec<Link>> {
    let mut stmt = conn.prepare(
        "SELECT link_id, canonical_root, root_dev, root_ino FROM knowledge_links
         WHERE project_id != ?1 ORDER BY link_id",
    )?;
    let links = stmt.query_map([project], Link::from_row)?;
    Ok(links.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn check_project(conn: &Connection, project: &str, mutable: bool) -> Result<()> {
    let archived: bool = conn
        .query_row(
            "SELECT archived FROM projects WHERE id = ?1",
            [project],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(CoreError::NotFound)?;
    if mutable && archived {
        Err(CoreError::Validation)
    } else {
        Ok(())
    }
}

fn ancestor_ids(path: &Path) -> Result<Vec<Identity>> {
    path.ancestors()
        .map(|ancestor| Ok(Root::bind(ancestor)?.identity()))
        .collect()
}

fn folder_name(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|value| value.to_str())
        .map(str::to_owned)
        .ok_or(CoreError::Validation)
}

fn status(folder_name: String, summary: Option<IndexSummary>) -> KnowledgeStatus {
    let Some(IndexSummary {
        indexed_at,
        note_count,
        skipped_count,
    }) = summary
    else {
        return KnowledgeStatus::NotIndexed { folder_name };
    };
    if note_count == 0 {
        KnowledgeStatus::Empty {
            folder_name,
            indexed_at,
            note_count,
            skipped_count,
        }
    } else {
        KnowledgeStatus::Ready {
            folder_name,
            indexed_at,
            note_count,
            skipped_count,
        }
    }
}

fn headings(text: &str, relative_path: &str) -> (String, Option<String>) {
    let mut in_fence = None;
    let mut headings = text.lines().filter_map(|line| {
        let line = line.trim_start();
        let fence = line
            .as_bytes()
            .first()
            .copied()
            .filter(|byte| matches!(byte, b'`' | b'~'));
        if let Some(byte) = fence {
            let count = line.bytes().take_while(|first| *first == byte).count();
            match in_fence {
                None if count >= 3 => {
                    in_fence = Some((byte, count));
                    return None;
                }
                Some((open, len))
                    if byte == open && count >= len && line[count..].trim().is_empty() =>
                {
                    in_fence = None;
                    return None;
                }
                _ => (),
            }
        }
        if in_fence.is_some() {
            return None;
        }
        let level = line.bytes().take_while(|byte| *byte == b'#').count();
        if !(1..=6).contains(&level) {
            return None;
        }
        let value = line[level..].strip_prefix([' ', '\t'])?.trim();
        (!value.is_empty()).then_some(value)
    });
    let title = headings
        .next()
        .or_else(|| {
            Path::new(relative_path)
                .file_name()
                .and_then(|name| name.to_str())
        })
        .unwrap_or("Untitled");
    (
        title.chars().take(160).collect(),
        headings
            .next()
            .map(|heading| heading.chars().take(160).collect()),
    )
}

fn hash(text: &str) -> String {
    let mut hex = String::with_capacity(64);
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for byte in Sha256::digest(text.as_bytes()) {
        hex.push(char::from(DIGITS[usize::from(byte >> 4)]));
        hex.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    hex
}
