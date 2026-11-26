import { useState, type FormEvent } from "react";
import { STATUS_LABEL } from "../domain/format";
import {
  charCount,
  hasErrors,
  optionalText,
  validateCheckpointFields,
  validateProjectFields,
  type FieldErrors,
} from "../domain/projects";
import { toPortError, type ErrorCode } from "../port/errors";
import { LIMITS, PROJECT_STATUSES, type Project, type ProjectInput, type ProjectStatus } from "../port/types";
import { Modal } from "./Modal";

const FAILURE_MESSAGE: Record<ErrorCode, string> = {
  validation: "Some fields need attention. Nothing was saved.",
  not_found: "This project no longer exists, so nothing was saved.",
  storage: "Couldn’t save to local storage. Nothing was saved and your text is still here — try again.",
};

function TextField({
  id,
  label,
  value,
  onChange,
  limit,
  rows,
  hint,
  error,
  required = false,
  autoFocus = false,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  limit: number;
  /** Renders a textarea when set. */
  rows?: number;
  hint?: string;
  error?: string;
  required?: boolean;
  autoFocus?: boolean;
}) {
  const length = charCount(value.trim());
  const describedBy = [hint && `${id}-hint`, error && `${id}-error`].filter(Boolean).join(" ") || undefined;
  const controlProps = {
    id,
    name: id,
    value,
    required,
    "aria-invalid": error ? true : undefined,
    "aria-describedby": describedBy,
    "data-autofocus": autoFocus ? "" : undefined,
  };
  return (
    <div className={`field${error ? " has-error" : ""}`}>
      <div className="field-label-row">
        <label htmlFor={id}>
          {label}
          {!required && (
            <span className="field-optional" aria-hidden="true">
              Optional
            </span>
          )}
        </label>
        {length >= limit * 0.8 && (
          <span className={`counter${length > limit ? " is-over" : ""}`}>
            {length} / {limit}
            <span className="visually-hidden"> characters</span>
          </span>
        )}
      </div>
      {hint && (
        <p id={`${id}-hint`} className="field-hint">
          {hint}
        </p>
      )}
      {rows ? (
        <textarea {...controlProps} rows={rows} onChange={(e) => onChange(e.target.value)} />
      ) : (
        <input {...controlProps} type="text" autoComplete="off" onChange={(e) => onChange(e.target.value)} />
      )}
      {error && (
        <p id={`${id}-error`} className="field-error">
          {error}
        </p>
      )}
    </div>
  );
}

function FormFailure({ code }: { code: ErrorCode | null }) {
  return (
    <div role="alert" className={code ? "form-failure" : "visually-hidden"}>
      {code ? FAILURE_MESSAGE[code] : ""}
    </div>
  );
}

function focusFirstInvalid(form: HTMLFormElement, fieldIds: string[], errors: object) {
  const first = fieldIds.find((id) => id in errors);
  if (first) form.querySelector<HTMLElement>(`[data-field="${first}"] input, [data-field="${first}"] textarea`)?.focus();
}

function DialogActions({ busy, submitLabel, onCancel }: { busy: boolean; submitLabel: string; onCancel: () => void }) {
  return (
    <div className="modal-actions">
      <button type="button" className="button" aria-disabled={busy} onClick={() => !busy && onCancel()}>
        Cancel
      </button>
      <button type="submit" className="button button-primary" aria-disabled={busy}>
        {busy ? "Saving…" : submitLabel}
      </button>
    </div>
  );
}

/**
 * Shared submit flow: validates locally, keeps the draft and shows a stable message when the
 * data source rejects, and leaves closing to the caller on success.
 */
function useSubmission<F extends string>(validate: () => FieldErrors<F>, fieldOrder: F[]) {
  const [submitted, setSubmitted] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ErrorCode | null>(null);

  const submit = async (event: FormEvent<HTMLFormElement>, save: () => Promise<void>) => {
    event.preventDefault();
    if (busy) return;
    setSubmitted(true);
    const errors = validate();
    if (hasErrors(errors)) {
      focusFirstInvalid(event.currentTarget, fieldOrder, errors);
      return;
    }
    setBusy(true);
    setFailure(null);
    try {
      await save();
    } catch (error) {
      setFailure(toPortError(error).code);
      setBusy(false);
    }
  };

  return { errors: submitted ? validate() : ({} as FieldErrors<F>), busy, failure, submit };
}

export function ProjectFormDialog({
  project,
  onSubmit,
  onDismiss,
}: {
  /** Edits this project when given; creates a new one otherwise. */
  project?: Project;
  onSubmit: (input: ProjectInput) => Promise<void>;
  onDismiss: () => void;
}) {
  const [name, setName] = useState(project?.name ?? "");
  const [status, setStatus] = useState<ProjectStatus>(project?.status ?? "active");
  const [nextStep, setNextStep] = useState(project?.nextStep ?? "");
  const [blocker, setBlocker] = useState(project?.blocker ?? "");
  const { errors, busy, failure, submit } = useSubmission(
    () => validateProjectFields({ name, nextStep, blocker }),
    ["name", "nextStep", "blocker"],
  );

  return (
    <Modal title={project ? "Edit project" : "New project"} busy={busy} onDismiss={onDismiss}>
      <form
        className="modal-body"
        noValidate
        aria-busy={busy}
        onSubmit={(event) =>
          submit(event, () =>
            onSubmit({
              name: name.trim(),
              status,
              nextStep: optionalText(nextStep),
              blocker: optionalText(blocker),
            }),
          )
        }
      >
        <div data-field="name">
          <TextField
            id="project-name"
            label="Name"
            value={name}
            onChange={setName}
            limit={LIMITS.name}
            error={errors.name}
            required
            autoFocus
          />
        </div>
        <fieldset className="field">
          <legend>Status</legend>
          <div className="segmented">
            {PROJECT_STATUSES.map((option) => (
              <label key={option} className="segmented-option">
                <input
                  type="radio"
                  name="project-status"
                  value={option}
                  checked={status === option}
                  onChange={() => setStatus(option)}
                />
                <span>{STATUS_LABEL[option]}</span>
              </label>
            ))}
          </div>
        </fieldset>
        <div data-field="nextStep">
          <TextField
            id="project-next-step"
            label="Next step"
            value={nextStep}
            onChange={setNextStep}
            limit={LIMITS.nextStep}
            rows={3}
            hint="The first thing to do when you come back."
            error={errors.nextStep}
          />
        </div>
        <div data-field="blocker">
          <TextField
            id="project-blocker"
            label="Blocker"
            value={blocker}
            onChange={setBlocker}
            limit={LIMITS.blocker}
            rows={2}
            hint="Active or paused projects with a blocker are marked Blocked and listed first."
            error={errors.blocker}
          />
        </div>
        <FormFailure code={failure} />
        <DialogActions busy={busy} submitLabel={project ? "Save changes" : "Create project"} onCancel={onDismiss} />
      </form>
    </Modal>
  );
}

export function CheckpointDialog({
  project,
  onSubmit,
  onDismiss,
}: {
  project: Project;
  /** `nextStep` is omitted when the user left it unchanged. */
  onSubmit: (input: { text: string; nextStep?: string }) => Promise<void>;
  onDismiss: () => void;
}) {
  const [text, setText] = useState("");
  const [nextStep, setNextStep] = useState(project.nextStep ?? "");
  const { errors, busy, failure, submit } = useSubmission(
    () => validateCheckpointFields({ text, nextStep }),
    ["text", "nextStep"],
  );

  return (
    <Modal title="Add checkpoint" subtitle={project.name} busy={busy} onDismiss={onDismiss}>
      <form
        className="modal-body"
        noValidate
        aria-busy={busy}
        onSubmit={(event) =>
          submit(event, () => {
            const changed = nextStep.trim() !== (project.nextStep ?? "").trim();
            return onSubmit({ text: text.trim(), ...(changed ? { nextStep: nextStep.trim() } : {}) });
          })
        }
      >
        <div data-field="text">
          <TextField
            id="checkpoint-text"
            label="Checkpoint"
            value={text}
            onChange={setText}
            limit={LIMITS.checkpoint}
            rows={7}
            hint="Where you left off: what changed, what you learned, what is still open."
            error={errors.text}
            required
            autoFocus
          />
        </div>
        <div data-field="nextStep">
          <TextField
            id="checkpoint-next-step"
            label="Next step"
            value={nextStep}
            onChange={setNextStep}
            limit={LIMITS.nextStep}
            rows={2}
            hint="Saved together with the checkpoint. Clear it to remove the next step."
            error={errors.nextStep}
          />
        </div>
        <FormFailure code={failure} />
        <DialogActions busy={busy} submitLabel="Save checkpoint" onCancel={onDismiss} />
      </form>
    </Modal>
  );
}
