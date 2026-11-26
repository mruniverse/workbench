import {
  compareProjects,
  hasErrors,
  isBlocked,
  isProjectStatus,
  optionalText,
  validateCheckpointFields,
  validateProjectFields,
} from "../domain/projects";
import { PortError, type ErrorCode } from "./errors";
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
  | "set_ui_state";

/** Test hooks exposed on `window.__workbenchFixtures` in fixture mode only. */
export interface FixtureControls {
  /** The next call to `command` rejects with `code` before touching any data. */
  failNext(command: FixtureCommand, code?: ErrorCode): void;
}

declare global {
  interface Window {
    __workbenchFixtures?: FixtureControls;
  }
}

interface FixtureState extends FixtureSeed {
  version: 1;
  clock: number;
  nextId: number;
  uiState: UiState;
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
  const pendingFailures = new Map<FixtureCommand, ErrorCode>();

  window.__workbenchFixtures = {
    failNext(command, code = "storage") {
      pendingFailures.set(command, code);
    },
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
  };
}
