import { invoke } from "@tauri-apps/api/core";
import { isBlocked, isProjectStatus } from "../domain/projects";
import { PortError, toKnowledgeError, toPortError } from "./errors";
import {
  DEFAULT_UI_STATE,
  PROJECT_TABS,
  VIEWS,
  type Checkpoint,
  type CheckpointInput,
  type Project,
  type ProjectDetail,
  type ProjectEvent,
  type ProjectInput,
  type ProjectPatch,
  type UiState,
  type WorkbenchPort,
  type KnowledgeHit,
  type KnowledgeNote,
  type KnowledgeStatus,
} from "./types";

type Raw = Record<string, unknown>;

/** A payload that does not match the contract is reported like any storage failure. */
function malformed(): never {
  throw new PortError("storage");
}

function record(value: unknown): Raw {
  return value !== null && typeof value === "object" ? (value as Raw) : malformed();
}

function str(value: unknown): string {
  return typeof value === "string" ? value : malformed();
}

function id(value: unknown): string {
  return typeof value === "number" && Number.isFinite(value) ? String(value) : str(value);
}

function num(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : malformed();
}

function optional<T>(value: unknown, decode: (v: unknown) => T): T | null {
  return value === null || value === undefined ? null : decode(value);
}

function status(value: unknown) {
  return isProjectStatus(value) ? value : malformed();
}

function decodeProject(value: unknown): Project {
  const raw = record(value);
  const projectStatus = status(raw.status);
  const blocker = optional(raw.blocker, str);
  return {
    id: id(raw.id),
    name: str(raw.name),
    status: projectStatus,
    archived: raw.archived === true,
    nextStep: optional(raw.nextStep, str),
    blocker,
    blocked: typeof raw.blocked === "boolean" ? raw.blocked : isBlocked(projectStatus, blocker),
    createdAt: num(raw.createdAt),
    updatedAt: num(raw.updatedAt),
    lastCheckpointAt: optional(raw.lastCheckpointAt, num),
  };
}

function decodeCheckpoint(value: unknown): Checkpoint {
  const raw = record(value);
  return { id: id(raw.id), text: str(raw.text), createdAt: num(raw.createdAt) };
}

function decodeDetail(value: unknown): ProjectDetail {
  const project = decodeProject(value);
  return { ...project, lastCheckpoint: optional(record(value).lastCheckpoint, decodeCheckpoint) };
}

/** Unknown event kinds are skipped so a newer core does not break the timeline. */
function decodeEvents(value: unknown): ProjectEvent[] {
  if (!Array.isArray(value)) malformed();
  const events: ProjectEvent[] = [];
  for (const item of value) {
    const raw = record(item);
    const base = { id: id(raw.id), projectId: id(raw.projectId), createdAt: num(raw.createdAt) };
    if (raw.kind === "checkpoint") events.push({ ...base, kind: "checkpoint", text: str(raw.text) });
    else if (raw.kind === "status_changed") {
      events.push({ ...base, kind: "status_changed", from: status(raw.from), to: status(raw.to) });
    }
  }
  return events;
}

function decodeUiState(value: unknown): UiState {
  if (value === null || value === undefined) return DEFAULT_UI_STATE;
  const raw = record(value);
  const view = VIEWS.find((v) => v === raw.view) ?? DEFAULT_UI_STATE.view;
  const tab = PROJECT_TABS.find((t) => t === raw.tab) ?? DEFAULT_UI_STATE.tab;
  return { view, tab, selectedProjectId: optional(raw.selectedProjectId, id) };
}

function count(value: unknown): number {
  const n = num(value);
  return Number.isSafeInteger(n) && n >= 0 ? n : malformed();
}

function decodeKnowledgeStatus(value: unknown): KnowledgeStatus {
  const raw = record(value);
  const kind = raw.kind;
  if (kind === "unlinked") return { kind };
  const folderName = str(raw.folderName);
  if (!folderName || folderName.includes("/") || folderName === "." || folderName === "..") malformed();
  if (kind === "not_indexed" || kind === "unavailable") return { kind, folderName };
  if (kind === "empty" || kind === "ready") {
    const noteCount = count(raw.noteCount);
    if ((kind === "empty") !== (noteCount === 0)) malformed();
    return { kind, folderName, indexedAt: count(raw.indexedAt), noteCount, skippedCount: count(raw.skippedCount) };
  }
  return malformed();
}

function source(value: unknown) {
  const raw = record(value);
  const relativePath = str(raw.relativePath);
  if (relativePath.split("/").some((part) => !part || part === "." || part === "..")) malformed();
  return { raw, id: str(raw.id), title: str(raw.title), relativePath };
}

function decodeHit(value: unknown): KnowledgeHit {
  const { raw, ...item } = source(value);
  return { ...item, heading: raw.heading === null ? null : str(raw.heading), snippet: str(raw.snippet) };
}

function decodeNote(value: unknown): KnowledgeNote {
  const { raw, ...item } = source(value);
  return { ...item, text: str(raw.text) };
}

async function call(
  command: string, args?: Record<string, unknown>, normalize: typeof toKnowledgeError = toPortError,
): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (error) {
    throw normalize(error);
  }
}

/** Desktop adapter: every call is one narrow Tauri command; args are camelCase. */
export function createTauriPort(): WorkbenchPort {
  return {
    kind: "desktop",
    now: () => Date.now(),
    listProjects: async ({ archived }) => {
      const value = await call("list_projects", { archived });
      return Array.isArray(value) ? value.map(decodeProject) : malformed();
    },
    getProject: async (projectId) => decodeDetail(await call("get_project", { id: projectId })),
    createProject: async (input: ProjectInput) => decodeProject(await call("create_project", { input })),
    updateProject: async (projectId, patch: ProjectPatch) =>
      decodeProject(await call("update_project", { id: projectId, patch })),
    addCheckpoint: async ({ projectId, text, nextStep }: CheckpointInput) => {
      const args: Record<string, unknown> = { projectId, text };
      if (nextStep !== undefined) args.nextStep = nextStep;
      return decodeProject(await call("add_checkpoint", args));
    },
    listEvents: async (projectId) => decodeEvents(await call("list_events", { projectId })),
    getUiState: async () => decodeUiState(await call("get_ui_state")),
    setUiState: async (state) => {
      await call("set_ui_state", { state });
    },
    knowledgeStatus: async (id) => decodeKnowledgeStatus(await call("knowledge_status", { id }, toKnowledgeError)),
    linkKnowledgeFolder: async (id) => {
      const value = await call("link_knowledge_folder", { id }, toKnowledgeError);
      return value === null ? null : decodeKnowledgeStatus(value);
    },
    unlinkKnowledgeFolder: async (id) => decodeKnowledgeStatus(await call("unlink_knowledge_folder", { id }, toKnowledgeError)),
    reindexKnowledge: async (id) => decodeKnowledgeStatus(await call("reindex_knowledge", { id }, toKnowledgeError)),
    searchKnowledge: async (id, query) => {
      const value = await call("search_knowledge", { id, query }, toKnowledgeError);
      return Array.isArray(value) ? value.map(decodeHit) : malformed();
    },
    readKnowledgeNote: async (id, noteId) => decodeNote(await call("read_knowledge_note", { id, noteId }, toKnowledgeError)),
  };
}
