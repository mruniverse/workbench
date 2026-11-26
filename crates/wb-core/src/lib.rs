//! Local SQLite core for Workbench.
//!
//! [`Store`] owns one SQLite connection and exposes the operations the desktop
//! adapter forwards over IPC. Every DTO serializes as camelCase JSON with string
//! IDs and epoch-millisecond timestamps; errors carry only a stable code.

mod error;
mod model;
mod store;

pub use error::{CoreError, Result};
pub use model::{
    BLOCKER_MAX_CHARS, CHECKPOINT_MAX_CHARS, Event, EventPayload, LastCheckpoint, NAME_MAX_CHARS,
    NEXT_STEP_MAX_CHARS, NewProject, Project, ProjectPatch, Status, Tab, UiState, View,
};
pub use store::{Clock, Store, SystemClock};
