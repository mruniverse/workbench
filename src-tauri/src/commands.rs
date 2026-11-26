use std::sync::Mutex;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tauri::ipc::{InvokeBody, Request};
use wb_core::{
    CoreError, Event, EventPayload, NewProject, Project, ProjectPatch, Result, Status, Store,
    UiState,
};

pub(crate) type Database = Mutex<Store>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectDto {
    id: String,
    name: String,
    status: Status,
    archived: bool,
    next_step: String,
    blocker: String,
    blocked: bool,
    created_at: i64,
    updated_at: i64,
    last_checkpoint_at: Option<i64>,
}

impl From<Project> for ProjectDto {
    fn from(project: Project) -> Self {
        Self {
            id: project.id,
            name: project.name,
            status: project.status,
            archived: project.archived,
            next_step: project.next_step,
            blocker: project.blocker,
            blocked: project.blocked,
            created_at: project.created_at,
            updated_at: project.updated_at,
            last_checkpoint_at: project
                .last_checkpoint
                .map(|checkpoint| checkpoint.created_at),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectInput {
    name: String,
    status: Status,
    next_step: Option<String>,
    blocker: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateProjectArgs {
    input: ProjectInput,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckpointDto {
    id: String,
    text: String,
    created_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectDetailDto {
    #[serde(flatten)]
    project: ProjectDto,
    last_checkpoint: Option<CheckpointDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EventDto {
    id: String,
    project_id: String,
    created_at: i64,
    #[serde(flatten)]
    payload: EventPayloadDto,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum EventPayloadDto {
    Checkpoint { text: String },
    StatusChanged { from: Status, to: Status },
}

impl From<Event> for EventDto {
    fn from(event: Event) -> Self {
        Self {
            id: event.id,
            project_id: event.project_id,
            created_at: event.created_at,
            payload: match event.payload {
                EventPayload::Checkpoint { text } => EventPayloadDto::Checkpoint { text },
                EventPayload::StatusChanged { from, to } => {
                    EventPayloadDto::StatusChanged { from, to }
                }
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListProjectsArgs {
    archived: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectEventsArgs {
    project_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateProjectArgs {
    id: String,
    patch: ProjectPatchInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectPatchInput {
    #[serde(default, deserialize_with = "present_value")]
    name: Option<String>,
    #[serde(default, deserialize_with = "present_value")]
    status: Option<Status>,
    #[serde(default, deserialize_with = "present_value")]
    archived: Option<bool>,
    #[serde(default, deserialize_with = "nullable_patch_text")]
    next_step: Option<String>,
    #[serde(default, deserialize_with = "nullable_patch_text")]
    blocker: Option<String>,
}

fn present_value<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Missing text keeps the old value; an explicit null clears it like an empty string.
fn nullable_patch_text<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    Option::<String>::deserialize(deserializer).map(|value| Some(value.unwrap_or_default()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddCheckpointArgs {
    project_id: String,
    text: String,
    next_step: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetUiStateArgs {
    state: UiState,
}

#[tauri::command]
pub(crate) fn list_projects(
    database: tauri::State<'_, Database>,
    request: Request<'_>,
) -> Result<Vec<ProjectDto>> {
    let ListProjectsArgs { archived } = arguments(&request)?;
    database
        .lock()
        .map_err(|_| CoreError::Storage)?
        .list_projects(archived)
        .map(|projects| projects.into_iter().map(Into::into).collect())
}

#[tauri::command]
pub(crate) fn get_project(
    database: tauri::State<'_, Database>,
    request: Request<'_>,
) -> Result<ProjectDetailDto> {
    let ProjectArgs { id } = arguments(&request)?;
    let store = database.lock().map_err(|_| CoreError::Storage)?;
    let project = store.get_project(&id)?.into();
    // The core summary has no event ID; use the first checkpoint in newest-first activity.
    let last_checkpoint = store.list_events(&id)?.into_iter().find_map(|event| {
        if let EventPayload::Checkpoint { text } = event.payload {
            Some(CheckpointDto {
                id: event.id,
                text,
                created_at: event.created_at,
            })
        } else {
            None
        }
    });
    Ok(ProjectDetailDto {
        project,
        last_checkpoint,
    })
}

#[tauri::command]
pub(crate) fn update_project(
    database: tauri::State<'_, Database>,
    request: Request<'_>,
) -> Result<ProjectDto> {
    let UpdateProjectArgs { id, patch } = arguments(&request)?;
    database
        .lock()
        .map_err(|_| CoreError::Storage)?
        .update_project(
            &id,
            &ProjectPatch {
                name: patch.name,
                status: patch.status,
                archived: patch.archived,
                next_step: patch.next_step,
                blocker: patch.blocker,
            },
        )
        .map(Into::into)
}

#[tauri::command]
pub(crate) fn add_checkpoint(
    database: tauri::State<'_, Database>,
    request: Request<'_>,
) -> Result<ProjectDto> {
    let AddCheckpointArgs {
        project_id,
        text,
        next_step,
    } = arguments(&request)?;
    database
        .lock()
        .map_err(|_| CoreError::Storage)?
        .add_checkpoint(&project_id, &text, next_step.as_deref())
        .map(Into::into)
}

#[tauri::command]
pub(crate) fn list_events(
    database: tauri::State<'_, Database>,
    request: Request<'_>,
) -> Result<Vec<EventDto>> {
    let ProjectEventsArgs { project_id } = arguments(&request)?;
    database
        .lock()
        .map_err(|_| CoreError::Storage)?
        .list_events(&project_id)
        .map(|events| events.into_iter().map(Into::into).collect())
}

#[tauri::command]
pub(crate) fn get_ui_state(database: tauri::State<'_, Database>) -> Result<UiState> {
    database
        .lock()
        .map_err(|_| CoreError::Storage)?
        .get_ui_state()
}

#[tauri::command]
pub(crate) fn set_ui_state(
    database: tauri::State<'_, Database>,
    request: Request<'_>,
) -> Result<()> {
    let SetUiStateArgs { state } = arguments(&request)?;
    database
        .lock()
        .map_err(|_| CoreError::Storage)?
        .set_ui_state(&state)
}

/// Decode inside the command so serde failures cannot echo submitted content over IPC.
fn arguments<T: DeserializeOwned>(request: &Request<'_>) -> Result<T> {
    match request.body() {
        InvokeBody::Json(value) => {
            serde_json::from_value(value.clone()).map_err(|_| CoreError::Validation)
        }
        InvokeBody::Raw(_) => Err(CoreError::Validation),
    }
}

#[tauri::command]
pub(crate) fn create_project(
    database: tauri::State<'_, Database>,
    request: Request<'_>,
) -> Result<ProjectDto> {
    let CreateProjectArgs { input } = arguments(&request)?;
    database
        .lock()
        .map_err(|_| CoreError::Storage)?
        .create_project(&NewProject {
            name: input.name,
            status: input.status,
            next_step: input.next_step.unwrap_or_default(),
            blocker: input.blocker.unwrap_or_default(),
        })
        .map(Into::into)
}
