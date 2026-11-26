use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};

// Limits count Unicode scalar values (`str::chars`), not bytes or UTF-16 units.
pub const NAME_MAX_CHARS: usize = 80;
pub const NEXT_STEP_MAX_CHARS: usize = 500;
pub const BLOCKER_MAX_CHARS: usize = 500;
pub const CHECKPOINT_MAX_CHARS: usize = 8000;

/// Maps a fieldless enum to the TEXT values its SQLite CHECK constraint accepts.
macro_rules! sql_text_enum {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl ToSql for $ty {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(match self { $(Self::$variant => $text),+ }.into())
            }
        }

        impl FromSql for $ty {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                match value.as_str()? {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(FromSqlError::InvalidType),
                }
            }
        }
    };
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Active,
    Paused,
    Done,
}
sql_text_enum!(Status { Active => "active", Paused => "paused", Done => "done" });

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    Dashboard,
    Projects,
}
sql_text_enum!(View { Dashboard => "dashboard", Projects => "projects" });

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    #[default]
    Activity,
    Knowledge,
}
sql_text_enum!(Tab { Activity => "activity", Knowledge => "knowledge" });

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub status: Status,
    /// Independent of `status`; archived projects are listed only by the Archived filter.
    pub archived: bool,
    /// Empty string means no next step.
    pub next_step: String,
    /// Empty string means no blocker.
    pub blocker: String,
    /// Derived: active or paused with a blocker that is not blank after trimming.
    pub blocked: bool,
    pub created_at: i64,
    /// Changes on any effective edit (including archiving) and on every checkpoint.
    pub updated_at: i64,
    /// `None` until the first checkpoint.
    pub last_checkpoint: Option<LastCheckpoint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastCheckpoint {
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProject {
    pub name: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub next_step: String,
    #[serde(default)]
    pub blocker: String,
}

/// Partial edit: `None` keeps the stored value, `Some("")` clears a text field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ProjectPatch {
    pub name: Option<String>,
    pub status: Option<Status>,
    pub archived: Option<bool>,
    pub next_step: Option<String>,
    pub blocker: Option<String>,
}

/// Activity entry; serializes flat with a `kind` discriminator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub project_id: String,
    pub created_at: i64,
    #[serde(flatten)]
    pub payload: EventPayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EventPayload {
    Checkpoint { text: String },
    StatusChanged { from: Status, to: Status },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UiState {
    pub view: View,
    pub selected_project_id: Option<String>,
    pub tab: Tab,
}

pub(crate) fn is_blocked(status: Status, blocker: &str) -> bool {
    status != Status::Done && !blocker.trim().is_empty()
}

pub(crate) fn check_len(text: &str, max_chars: usize) -> Result<()> {
    if text.chars().count() <= max_chars {
        Ok(())
    } else {
        Err(CoreError::Validation)
    }
}

/// Returns the trimmed name, which must be non-empty and within [`NAME_MAX_CHARS`].
pub(crate) fn valid_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::Validation);
    }
    check_len(name, NAME_MAX_CHARS)?;
    Ok(name)
}

pub(crate) fn check_checkpoint_text(text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(CoreError::Validation);
    }
    check_len(text, CHECKPOINT_MAX_CHARS)
}
