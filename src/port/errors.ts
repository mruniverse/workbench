export const ERROR_CODES = ["validation", "not_found", "storage"] as const;
export type ErrorCode = (typeof ERROR_CODES)[number];

const KNOWLEDGE_ERROR_CODES = [
  ...ERROR_CODES,
  "folder_conflict", "folder_unavailable", "index_limit", "source_changed", "knowledge_busy",
] as const;
export type KnowledgeErrorCode = (typeof KNOWLEDGE_ERROR_CODES)[number];

/** Stable, content-free error raised by a port implementation. */
export class PortError<Code extends KnowledgeErrorCode = ErrorCode> extends Error {
  constructor(readonly code: Code) {
    super(code);
    this.name = "PortError";
  }
}

function normalize<Code extends KnowledgeErrorCode>(
  error: unknown, accepted: readonly Code[], fallback: Code,
): PortError<Code> {
  const fields = error && typeof error === "object" ? error as Record<string, unknown> : {};
  for (const candidate of [error, fields.code, fields.kind, fields.type]) {
    const code = accepted.find((value) => value === candidate);
    if (code) return new PortError(code);
  }
  return new PortError(fallback);
}

/** Normalizes project errors to the original project contract, without exposing raw messages. */
export function toPortError(error: unknown): PortError {
  return normalize(error, ERROR_CODES, "storage");
}

/** Normalizes Knowledge errors separately so project forms do not handle folder-specific states. */
export function toKnowledgeError(error: unknown): PortError<KnowledgeErrorCode> {
  return normalize(error, KNOWLEDGE_ERROR_CODES, "storage");
}
