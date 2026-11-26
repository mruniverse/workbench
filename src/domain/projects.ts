import { LIMITS, PROJECT_STATUSES, type Project, type ProjectStatus } from "../port/types";

/** Length in Unicode code points, the unit the core uses for limits. */
export function charCount(text: string): number {
  return Array.from(text).length;
}

export function isProjectStatus(value: unknown): value is ProjectStatus {
  return typeof value === "string" && (PROJECT_STATUSES as readonly string[]).includes(value);
}

/** Active or paused with a non-blank blocker; done projects are never blocked. */
export function isBlocked(status: ProjectStatus, blocker: string | null): boolean {
  return status !== "done" && (blocker ?? "").trim() !== "";
}

/** Dashboard order: blocked first, least recently updated, lowercase name, then ID. */
export function compareProjects(a: Project, b: Project): number {
  if (a.blocked !== b.blocked) return a.blocked ? -1 : 1;
  if (a.updatedAt !== b.updatedAt) return a.updatedAt - b.updatedAt;
  const nameA = a.name.toLowerCase();
  const nameB = b.name.toLowerCase();
  if (nameA !== nameB) return nameA < nameB ? -1 : 1;
  if (a.id === b.id) return 0;
  return a.id < b.id ? -1 : 1;
}

/** Trims optional text and turns blank values into null. */
export function optionalText(value: string | null | undefined): string | null {
  const trimmed = (value ?? "").trim();
  return trimmed === "" ? null : trimmed;
}

export type ProjectField = "name" | "nextStep" | "blocker";
export type CheckpointField = "text" | "nextStep";
export type FieldErrors<F extends string> = Partial<Record<F, string>>;

function tooLong(label: string, limit: number): string {
  return `${label} must be ${limit} characters or fewer.`;
}

export function validateProjectFields(fields: {
  name?: string;
  nextStep?: string | null;
  blocker?: string | null;
}): FieldErrors<ProjectField> {
  const errors: FieldErrors<ProjectField> = {};
  if (fields.name !== undefined) {
    const name = fields.name.trim();
    if (name === "") errors.name = "Enter a project name.";
    else if (charCount(name) > LIMITS.name) errors.name = tooLong("Name", LIMITS.name);
  }
  if (charCount((fields.nextStep ?? "").trim()) > LIMITS.nextStep) {
    errors.nextStep = tooLong("Next step", LIMITS.nextStep);
  }
  if (charCount((fields.blocker ?? "").trim()) > LIMITS.blocker) {
    errors.blocker = tooLong("Blocker", LIMITS.blocker);
  }
  return errors;
}

export function validateCheckpointFields(fields: {
  text: string;
  nextStep?: string;
}): FieldErrors<CheckpointField> {
  const errors: FieldErrors<CheckpointField> = {};
  const text = fields.text.trim();
  if (text === "") errors.text = "Describe where you left off.";
  else if (charCount(text) > LIMITS.checkpoint) errors.text = tooLong("Checkpoint", LIMITS.checkpoint);
  if (charCount((fields.nextStep ?? "").trim()) > LIMITS.nextStep) {
    errors.nextStep = tooLong("Next step", LIMITS.nextStep);
  }
  return errors;
}

export function hasErrors(errors: object): boolean {
  return Object.keys(errors).length > 0;
}
