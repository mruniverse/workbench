use std::{
    path::PathBuf,
    sync::{Arc, Mutex, TryLockError},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tauri::{
    AppHandle, Runtime, State,
    ipc::{InvokeBody, Request},
};
#[cfg(not(test))]
use tauri_plugin_dialog::DialogExt;
use wb_core::{
    CoreError, Event, EventPayload, NewProject, Project, ProjectPatch, Result, Status, Store,
    UiState,
};
use wb_core::{KnowledgeHit, KnowledgeNote, KnowledgeStatus, SystemClock};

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

pub(crate) struct Knowledge {
    database: PathBuf,
    gate: Arc<Mutex<()>>,
    #[cfg(test)]
    pub(crate) selection: Arc<Mutex<Option<PathBuf>>>,
}

impl Knowledge {
    pub(crate) fn new(database: PathBuf) -> Self {
        Self {
            database,
            gate: Arc::new(Mutex::new(())),
            #[cfg(test)]
            selection: Arc::new(Mutex::new(None)),
        }
    }

    async fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let gate = Arc::clone(&self.gate);
        let database = self.database.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _permit = gate.try_lock().map_err(|error| match error {
                TryLockError::WouldBlock => CoreError::KnowledgeBusy,
                TryLockError::Poisoned(_) => CoreError::Storage,
            })?;
            // No filesystem scan or native dialog holds the project UI's Store mutex.
            let mut store = Store::open(&database, Box::new(SystemClock))?;
            operation(&mut store)
        })
        .await
        .map_err(|_| CoreError::Storage)?
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchKnowledgeArgs {
    id: String,
    query: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadKnowledgeArgs {
    id: String,
    note_id: String,
}

#[tauri::command]
pub(crate) async fn knowledge_status(
    knowledge: State<'_, Knowledge>,
    request: Request<'_>,
) -> Result<KnowledgeStatus> {
    let ProjectArgs { id } = arguments(&request)?;
    knowledge
        .run(move |store| store.knowledge_status(&id))
        .await
}

#[tauri::command]
pub(crate) async fn link_knowledge_folder<R: Runtime>(
    knowledge: State<'_, Knowledge>,
    request: Request<'_>,
    app: AppHandle<R>,
) -> Result<Option<KnowledgeStatus>> {
    let ProjectArgs { id } = arguments(&request)?;
    #[cfg(test)]
    let selection = Arc::clone(&knowledge.selection);
    knowledge
        .run(move |store| {
            if store.get_project(&id)?.archived {
                return Err(CoreError::Validation);
            }
            #[cfg(not(test))]
            let path = {
                use tauri::Manager;
                let mut picker = app.dialog().file().set_title("Choose a Knowledge folder");
                if let Some(window) = app.get_webview_window("main") {
                    picker = picker.set_parent(&window);
                }
                picker
                    .blocking_pick_folder()
                    .map(|file| file.into_path().map_err(|_| CoreError::Validation))
                    .transpose()?
            };
            #[cfg(test)]
            let path = {
                let _ = app;
                selection.lock().map_err(|_| CoreError::Storage)?.take()
            };
            path.map(|folder| store.link_knowledge_folder(&id, &folder))
                .transpose()
        })
        .await
}

#[tauri::command]
pub(crate) async fn unlink_knowledge_folder(
    knowledge: State<'_, Knowledge>,
    request: Request<'_>,
) -> Result<KnowledgeStatus> {
    let ProjectArgs { id } = arguments(&request)?;
    knowledge
        .run(move |store| store.unlink_knowledge_folder(&id))
        .await
}

#[tauri::command]
pub(crate) async fn reindex_knowledge(
    knowledge: State<'_, Knowledge>,
    request: Request<'_>,
) -> Result<KnowledgeStatus> {
    let ProjectArgs { id } = arguments(&request)?;
    knowledge
        .run(move |store| store.reindex_knowledge(&id))
        .await
}

#[tauri::command]
pub(crate) async fn search_knowledge(
    knowledge: State<'_, Knowledge>,
    request: Request<'_>,
) -> Result<Vec<KnowledgeHit>> {
    let SearchKnowledgeArgs { id, query } = arguments(&request)?;
    knowledge
        .run(move |store| store.search_knowledge(&id, &query))
        .await
}

#[tauri::command]
pub(crate) async fn read_knowledge_note(
    knowledge: State<'_, Knowledge>,
    request: Request<'_>,
) -> Result<KnowledgeNote> {
    let ReadKnowledgeArgs { id, note_id } = arguments(&request)?;
    knowledge
        .run(move |store| store.read_knowledge_note(&id, &note_id))
        .await
}
