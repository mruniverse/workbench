import {
  compareProjects,
  hasErrors,
  isBlocked,
  isProjectStatus,
  optionalText,
  validateCheckpointFields,
  validateProjectFields,
} from "../domain/projects";
import { PortError, type KnowledgeErrorCode } from "./errors";
import { EMPTY_SEED, FIXTURE_NOW, SAMPLE_SEED, type FixtureSeed, type StoredProject } from "./fixture-data";
import {
  DEFAULT_UI_STATE,
  PROJECT_TABS,
  VIEWS,
  type Project,
  type ProjectDetail,
  type ProjectEvent,
  type UiState,
  type WorkbenchPort,
  type KnowledgeStatus,
  type KnowledgeHit,
  type KnowledgeNote,
} from "./types";

/**
 * Browser-only adapter backed by fictitious data in localStorage. It mirrors the core rules
 * (validation, ordering, atomic checkpoint) so UI journeys can be tested without Tauri.
 */

export type FixtureCommand =
  | "list_projects"
  | "get_project"
  | "create_project"
  | "update_project"
  | "add_checkpoint"
  | "list_events"
  | "get_ui_state"
  | "set_ui_state"
  | "knowledge_status"
  | "link_knowledge_folder"
  | "unlink_knowledge_folder"
  | "reindex_knowledge"
  | "search_knowledge"
  | "read_knowledge_note";

/** Test hooks exposed on `window.__workbenchFixtures` in fixture mode only. */
export interface FixtureControls {
  /** The next call to `command` rejects with `code` before touching any data. */
  failNext(command: FixtureCommand, code?: KnowledgeErrorCode): void;
  setKnowledgeSource(projectId: string, source: string | null): void;
  cancelNextFolderChoice(): void;
}

declare global {
  interface Window {
    __workbenchFixtures?: FixtureControls;
  }
}

interface FixtureKnowledge {
  status: Exclude<KnowledgeStatus, { kind: "unlinked" }>;
  source: string | null;
  indexedSource: string | null;
  hit: KnowledgeHit | null;
}

interface FixtureState extends FixtureSeed {
  version: 1;
  clock: number;
  nextId: number;
  uiState: UiState;
  knowledge?: Record<string, FixtureKnowledge>;
}

const STORAGE_KEY = "workbench.fixtures.v1";
const TICK = 60_000;

function seedState(seed: FixtureSeed): FixtureState {
  return {
    version: 1,
    clock: FIXTURE_NOW,
    nextId: 100,
    uiState: DEFAULT_UI_STATE,
    ...structuredClone(seed),
  };
}

function loadState(scenario: string | null): FixtureState {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (stored) {
      const parsed = JSON.parse(stored) as FixtureState;
      if (parsed.version === 1) return parsed;
    }
  } catch {
    // Unreadable fixture state falls back to a fresh seed.
  }
  return seedState(scenario === "empty" ? EMPTY_SEED : SAMPLE_SEED);
}

function isUiState(value: unknown): value is UiState {
  if (!value || typeof value !== "object") return false;
  const state = value as Record<string, unknown>;
  return (
    VIEWS.some((v) => v === state.view) &&
    PROJECT_TABS.some((t) => t === state.tab) &&
    (state.selectedProjectId === null || typeof state.selectedProjectId === "string")
  );
}

export function createFixturePort(scenario: string | null): WorkbenchPort {
  const state = loadState(scenario);
  const pendingFailures = new Map<FixtureCommand, KnowledgeErrorCode>();
  const knowledge = state.knowledge = state.knowledge ?? {};
  let cancelChoice = false;

  window.__workbenchFixtures = {
    failNext(command, code = "storage") {
      pendingFailures.set(command, code);
    },
    setKnowledgeSource(projectId, source) {
      if (knowledge[projectId]) knowledge[projectId].source = source;
      persist();
    },
    cancelNextFolderChoice() { cancelChoice = true; },
  };

  const persist = () => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // Fixture mode keeps working in memory when storage is unavailable.
    }
  };

  const guard = (command: FixtureCommand) => {
    const code = pendingFailures.get(command);
    if (code) {
      pendingFailures.delete(command);
      throw new PortError(code);
    }
  };

  const tick = () => {
    state.clock += TICK;
    return state.clock;
  };

  const find = (id: string): StoredProject => {
    const project = state.projects.find((p) => p.id === id);
    if (!project) throw new PortError("not_found");
    return project;
  };

  const checkpointsOf = (projectId: string) =>
    state.events
      .filter((e): e is Extract<ProjectEvent, { kind: "checkpoint" }> => e.projectId === projectId && e.kind === "checkpoint")
      .sort((a, b) => b.createdAt - a.createdAt);

  const toProject = (stored: StoredProject): Project => ({
    ...structuredClone(stored),
    blocked: isBlocked(stored.status, stored.blocker),
    lastCheckpointAt: checkpointsOf(stored.id)[0]?.createdAt ?? null,
  });

  const newId = (prefix: string) => `${prefix}-${state.nextId++}`;
  const requireActive = (id: string) => {
    if (find(id).archived) throw new PortError("validation");
  };
  const linked = (id: string) => {
    find(id);
    const entry = knowledge[id];
    if (!entry) throw new PortError("not_found");
    if (entry.status.kind === "unavailable") throw new PortError("folder_unavailable");
    return entry;
  };
  const normalize = (value: string) => value.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

  return {
    kind: "fixtures",
    now: () => state.clock,

    async listProjects({ archived }) {
      guard("list_projects");
      return state.projects
        .filter((p) => p.archived === archived)
        .map(toProject)
        .sort(compareProjects);
    },

    async getProject(id): Promise<ProjectDetail> {
      guard("get_project");
      const project = find(id);
      const last = checkpointsOf(id)[0];
      return {
        ...toProject(project),
        lastCheckpoint: last ? { id: last.id, text: last.text, createdAt: last.createdAt } : null,
      };
    },

    async createProject(input) {
      guard("create_project");
      if (!isProjectStatus(input.status) || hasErrors(validateProjectFields(input))) {
        throw new PortError("validation");
      }
      const at = tick();
      const project: StoredProject = {
        id: newId("p"),
        name: input.name.trim(),
        status: input.status,
        archived: false,
        nextStep: optionalText(input.nextStep),
        blocker: optionalText(input.blocker),
        createdAt: at,
        updatedAt: at,
      };
      state.projects.push(project);
      persist();
      return toProject(project);
    },

    async updateProject(id, patch) {
      guard("update_project");
      const project = find(id);
      if (
        (patch.status !== undefined && !isProjectStatus(patch.status)) ||
        hasErrors(validateProjectFields(patch))
      ) {
        throw new PortError("validation");
      }
      const at = tick();
      if (patch.status !== undefined && patch.status !== project.status) {
        state.events.push({
          id: newId("e"),
          projectId: id,
          kind: "status_changed",
          createdAt: at,
          from: project.status,
          to: patch.status,
        });
        project.status = patch.status;
      }
      if (patch.name !== undefined) project.name = patch.name.trim();
      if (patch.nextStep !== undefined) project.nextStep = optionalText(patch.nextStep);
      if (patch.blocker !== undefined) project.blocker = optionalText(patch.blocker);
      if (patch.archived !== undefined) project.archived = patch.archived;
      project.updatedAt = at;
      persist();
      return toProject(project);
    },

    async addCheckpoint({ projectId, text, nextStep }) {
      guard("add_checkpoint");
      const project = find(projectId);
      if (hasErrors(validateCheckpointFields({ text, nextStep }))) throw new PortError("validation");
      const at = tick();
      state.events.push({ id: newId("e"), projectId, kind: "checkpoint", createdAt: at, text: text.trim() });
      if (nextStep !== undefined) project.nextStep = optionalText(nextStep);
      project.updatedAt = at;
      persist();
      return toProject(project);
    },

    async listEvents(projectId) {
      guard("list_events");
      find(projectId);
      return structuredClone(
        state.events
          .filter((e) => e.projectId === projectId)
          .sort((a, b) => b.createdAt - a.createdAt || (a.id < b.id ? 1 : -1)),
      );
    },

    async getUiState() {
      guard("get_ui_state");
      return { ...state.uiState };
    },

    async setUiState(next) {
      guard("set_ui_state");
      if (!isUiState(next)) throw new PortError("validation");
      state.uiState = { ...next };
      persist();
    },
    async knowledgeStatus(id) {
      guard("knowledge_status");
      find(id);
      return knowledge[id]?.status ?? { kind: "unlinked" };
    },
    async linkKnowledgeFolder(id) {
      guard("link_knowledge_folder");
      requireActive(id);
      if (cancelChoice) { cancelChoice = false; return null; }
      const status = { kind: "not_indexed", folderName: "Sample notes" } as const;
      knowledge[id] = {
        status,
        source: "# Release notes\n\nCheck the release checklist.\n\n<img src=placeholder>",
        indexedSource: null,
        hit: null,
      };
      persist();
      return status;
    },
    async unlinkKnowledgeFolder(id) {
      guard("unlink_knowledge_folder");
      requireActive(id);
      delete knowledge[id];
      persist();
      return { kind: "unlinked" };
    },
    async reindexKnowledge(id) {
      guard("reindex_knowledge");
      requireActive(id);
      const entry = linked(id);
      const { source } = entry;
      const indexedAt = tick();
      const hit: KnowledgeHit | null = source === null ? null : {
        id: newId("note"), title: source.match(/^# (.*)$/m)?.[1] ?? "Release notes",
        relativePath: "docs/release.md", heading: null,
        snippet: source.split("\n").find((line) => line.trim() && !line.startsWith("#")) ?? "",
      };
      entry.status = {
        kind: hit ? "ready" : "empty", folderName: entry.status.folderName,
        indexedAt, noteCount: hit ? 1 : 0, skippedCount: 0,
      };
      entry.hit = hit;
      entry.indexedSource = source;
      persist();
      return entry.status;
    },
    async searchKnowledge(id, query) {
      guard("search_knowledge");
      const entry = linked(id);
      const terms = normalize(query).trim().split(/\s+/).filter(Boolean);
      if (Array.from(query).length > 200 || terms.length > 8) throw new PortError("validation");
      if (entry.status.kind !== "ready" || !entry.hit || !entry.indexedSource || !terms.length) return [];
      const text = normalize(entry.indexedSource);
      return terms.every((term) => text.includes(term)) ? [structuredClone(entry.hit)] : [];
    },
    async readKnowledgeNote(id, noteId): Promise<KnowledgeNote> {
      guard("read_knowledge_note");
      const { hit, source, indexedSource } = linked(id);
      if (!hit || hit.id !== noteId) throw new PortError("not_found");
      if (source === null || source !== indexedSource) throw new PortError("source_changed");
      return { id: hit.id, title: hit.title, relativePath: hit.relativePath, text: source };
    },
  };
}
