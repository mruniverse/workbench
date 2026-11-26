export const ERROR_CODES = ["validation", "not_found", "storage"] as const;
export type ErrorCode = (typeof ERROR_CODES)[number];

/** Stable, content-free error raised by every port implementation. */
export class PortError extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode) {
    super(code);
    this.name = "PortError";
    this.code = code;
  }
}

function isErrorCode(value: unknown): value is ErrorCode {
  return typeof value === "string" && (ERROR_CODES as readonly string[]).includes(value);
}

/**
 * Normalizes anything thrown by a data source into a PortError.
 *
 * @param error a rejected IPC value: a bare code, an object carrying `code`/`kind`, or anything else
 * @returns the matching PortError; unrecognized values become `storage` so no raw text reaches the UI
 */
export function toPortError(error: unknown): PortError {
  if (error instanceof PortError) return error;
  if (isErrorCode(error)) return new PortError(error);
  if (error && typeof error === "object") {
    const record = error as Record<string, unknown>;
    for (const key of ["code", "kind", "type"]) {
      const value = record[key];
      if (isErrorCode(value)) return new PortError(value);
    }
  }
  return new PortError("storage");
}
