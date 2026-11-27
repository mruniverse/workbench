/**
 * Typed contract between the UI and its data source.
 *
 * The desktop adapter maps these calls 1:1 onto Tauri commands; the browser-only fixture adapter
 * mirrors the core rules for UI journeys and stores its separate demo state in `localStorage`.
 * DTO fields are camelCase, dates are epoch milliseconds and IDs are opaque strings.
 */

export const PROJECT_STATUSES = ["active", "paused", "done"] as const;
export type ProjectStatus = (typeof PROJECT_STATUSES)[number];

export const VIEWS = ["dashboard", "projects"] as const;
export type View = (typeof VIEWS)[number];

export const PROJECT_TABS = ["activity", "knowledge"] as const;
export type ProjectTab = (typeof PROJECT_TABS)[number];

/** Character limits shared with the core; counted in Unicode code points. */
export const LIMITS = {
  name: 80,
  nextStep: 500,
  blocker: 500,
  checkpoint: 8000,
} as const;

export interface Project {
  id: string;
  name: string;
  status: ProjectStatus;
  archived: boolean;
  /** Empty or null when the project has no next step. */
  nextStep: string | null;
  /** Free text; the project counts as blocked only when `blocked` is true. */
  blocker: string | null;
  /** Derived by the data source: active or paused with a non-blank blocker. */
  blocked: boolean;
  createdAt: number;
  updatedAt: number;
  lastCheckpointAt: number | null;
}

export interface Checkpoint {
  id: string;
  text: string;
  createdAt: number;
}

export interface ProjectDetail extends Project {
  lastCheckpoint: Checkpoint | null;
}

export type ProjectEvent =
  | {
      id: string;
      projectId: string;
      kind: "checkpoint";
      createdAt: number;
      text: string;
    }
  | {
      id: string;
      projectId: string;
      kind: "status_changed";
      createdAt: number;
      from: ProjectStatus;
      to: ProjectStatus;
    };

export interface ProjectInput {
  name: string;
  status: ProjectStatus;
  nextStep: string | null;
  blocker: string | null;
}

/** Only the fields present are changed. */
export type ProjectPatch = Partial<ProjectInput> & { archived?: boolean };

export interface CheckpointInput {
  projectId: string;
  text: string;
  /**
   * Saved in the same transaction as the checkpoint. Omit to keep the current next step;
   * an empty string clears it.
   */
  nextStep?: string;
}

export interface UiState {
  view: View;
  selectedProjectId: string | null;
  tab: ProjectTab;
}

export const DEFAULT_UI_STATE: UiState = {
  view: "dashboard",
  selectedProjectId: null,
  tab: "activity",
};

export type PortKind = "desktop" | "fixtures";

export interface WorkbenchPort {
  readonly kind: PortKind;
  /** Clock used to render relative dates; fixed in fixture mode. */
  now(): number;
  /** Non-archived projects in dashboard order, or only archived ones. */
  listProjects(filter: { archived: boolean }): Promise<Project[]>;
  getProject(id: string): Promise<ProjectDetail>;
  createProject(input: ProjectInput): Promise<Project>;
  updateProject(id: string, patch: ProjectPatch): Promise<Project>;
  addCheckpoint(input: CheckpointInput): Promise<Project>;
  /** Newest first. */
  listEvents(projectId: string): Promise<ProjectEvent[]>;
  getUiState(): Promise<UiState>;
  setUiState(state: UiState): Promise<void>;
  knowledgeStatus(id: string): Promise<KnowledgeStatus>;
  linkKnowledgeFolder(id: string): Promise<KnowledgeStatus | null>;
  unlinkKnowledgeFolder(id: string): Promise<KnowledgeStatus>;
  reindexKnowledge(id: string): Promise<KnowledgeStatus>;
  searchKnowledge(id: string, query: string): Promise<KnowledgeHit[]>;
  readKnowledgeNote(id: string, noteId: string): Promise<KnowledgeNote>;
}

export type KnowledgeStatus =
  | { kind: "unlinked" }
  | { kind: "not_indexed" | "unavailable"; folderName: string }
  | { kind: "empty" | "ready"; folderName: string; indexedAt: number; noteCount: number; skippedCount: number };
export interface KnowledgeHit { id: string; title: string; relativePath: string; heading: string | null; snippet: string }
export interface KnowledgeNote { id: string; title: string; relativePath: string; text: string }
