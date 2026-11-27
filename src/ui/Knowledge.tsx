import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { toKnowledgeError, type KnowledgeErrorCode } from "../port/errors";
import type { KnowledgeHit, KnowledgeNote, KnowledgeStatus, WorkbenchPort } from "../port/types";
import { Modal } from "./Modal";

type Action = "status" | "link" | "unlink" | "index" | "read";
type Failure = { action: Action | "search"; code: KnowledgeErrorCode };
type Confirmation = "replace" | "unlink";

const errors: Record<KnowledgeErrorCode, string> = {
  validation: "This action is not available for this project.",
  not_found: "This item is no longer available.",
  storage: "Something went wrong. Try again.",
  folder_conflict: "This folder overlaps with another project's Knowledge folder. Choose a separate folder.",
  folder_unavailable: "The linked folder is unavailable. Restore it or choose a different folder.",
  index_limit: "This folder exceeds the indexing limits. Choose a smaller folder or reduce its contents.",
  source_changed: "This note changed or was removed. Reindex to refresh the source.",
  knowledge_busy: "Knowledge is busy. Try again once the current operation finishes.",
};

export function KnowledgePanel({ projectId, projectName, archived, port }: {
  projectId: string; projectName: string; archived: boolean; port: WorkbenchPort;
}) {
  // Parents mount by project ID; cleanup also protects against an older request after navigation.
  const [status, setStatus] = useState<KnowledgeStatus | null>(null);
  const [busy, setBusy] = useState<Action | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [confirm, setConfirm] = useState<Confirmation | null>(null);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<{ term: string; hits: KnowledgeHit[] } | null>(null);
  const [note, setNote] = useState<KnowledgeNote | null>(null);
  const [loading, setLoading] = useState(false);
  const job = useRef<object | null>(null);
  const unread = useRef<string | null>(null);
  const hitButtons = useRef(new Map<string, HTMLButtonElement>());
  const readerHeading = useRef<HTMLHeadingElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const term = query.trim();
  const available = status?.kind === "ready";

  useEffect(() => {
    const token = {};
    job.current = token;
    setFailure(null);
    setBusy("status");
    void port.knowledgeStatus(projectId).then((next) => {
      if (job.current === token) setStatus(next);
    }).catch((error: unknown) => {
      if (job.current === token) setFailure({ action: "status", code: toKnowledgeError(error).code });
    }).finally(() => {
      if (job.current === token) { job.current = null; setBusy(null); }
    });
    return () => { job.current = null; };
  }, [port, projectId]);

  useEffect(() => {
    if (!available || !term) return;
    let current = true;
    setLoading(true);
    const timer = window.setTimeout(() => {
      void port.searchKnowledge(projectId, term).then((hits) => {
        if (!current) return;
        setResults({ term, hits });
        setFailure((previous) => previous?.action === "search" ? null : previous);
      }).catch((error: unknown) => {
        if (!current) return;
        const code = toKnowledgeError(error).code;
        if (code === "folder_unavailable") {
          setStatus((previous) => previous?.kind === "ready" ? { kind: "unavailable", folderName: previous.folderName } : previous);
          setResults(null);
          setNote(null);
          setFailure({ action: "search", code });
        } else {
          setFailure((previous) => previous && previous.action !== "search" ? previous : { action: "search", code });
        }
      }).finally(() => { if (current) setLoading(false); });
    }, 160);
    return () => { current = false; window.clearTimeout(timer); };
  }, [available, port, projectId, status, term]);

  useLayoutEffect(() => {
    if (note) readerHeading.current?.focus();
    else if (unread.current) {
      (hitButtons.current.get(unread.current) ?? input.current)?.focus();
      unread.current = null;
    }
  }, [note]);

  async function act<T>(action: Action, work: () => Promise<T>, apply: (next: T) => void) {
    if (job.current) return;
    const token = {};
    job.current = token;
    setFailure(null);
    setBusy(action);
    try {
      const next = await work();
      if (job.current === token) apply(next);
    } catch (error) {
      if (job.current !== token) return;
      const code = toKnowledgeError(error).code;
      if (code === "folder_unavailable" && status && status.kind !== "unlinked") {
        setStatus({ kind: "unavailable", folderName: status.folderName });
        setResults(null);
        setNote(null);
      }
      setFailure({ action, code });
    } finally {
      if (job.current === token) { job.current = null; setBusy(null); }
    }
  }

  const link = () => act("link", () => port.linkKnowledgeFolder(projectId), (next) => {
    if (!next) { setFailure(failure); return; }
    setStatus(next);
    setResults(null);
    setQuery("");
  });
  const unlink = () => act("unlink", () => port.unlinkKnowledgeFolder(projectId), (next) => {
    setStatus(next);
    setResults(null);
    setQuery("");
  });
  const index = () => act("index", () => port.reindexKnowledge(projectId), (next) => {
    setResults(null);
    setStatus(next);
  });
  const read = (id: string) => act("read", () => port.readKnowledgeNote(projectId, id), (next) => {
    unread.current = id;
    setNote(next);
  });

  const readyOrEmpty = status?.kind === "ready" || status?.kind === "empty";
  const countLabel = status?.kind === "ready"
    ? `${status.noteCount} ${status.noteCount === 1 ? "note" : "notes"} indexed.`
    : status?.kind === "empty" ? "No Markdown notes found." : null;
  const isBusy = busy !== null;
  const hits = results?.term === term ? results.hits : null;
  const retained = failure?.action === "index" && readyOrEmpty;
  const errorText = failure?.action === "search" && failure.code === "validation"
    ? "Use up to 8 search terms and 200 characters."
    : failure ? errors[failure.code] : null;

  return (
    <section className="knowledge-panel" aria-label={`${projectName} Knowledge`}>
      {note ? (
        <article className="knowledge-reader">
          <button className="button button-secondary" type="button" onClick={() => setNote(null)}>Back to results</button>
          <h3 ref={readerHeading} tabIndex={-1}>{note.title}</h3>
          <p className="knowledge-path">{note.relativePath}</p>
          <pre className="knowledge-text">{note.text}</pre>
        </article>
      ) : (
        <>
          <header className="knowledge-heading">
            <h3>Local notes</h3>
            <p>Search Markdown notes from a folder you choose. Workbench does not change your source files.</p>
          </header>
          {busy === "status" && <p role="status">Checking your folder…</p>}
          {status?.kind === "unlinked" && (
            <div className="knowledge-folder">
              <p>No folder linked.</p>
              {!archived && <button className="button button-primary" type="button" disabled={isBusy} onClick={() => void link()}>Choose folder</button>}
            </div>
          )}
          {status && status.kind !== "unlinked" && (
            <div className="knowledge-folder">
              <strong className="knowledge-path">{status.folderName}</strong>
              {status.kind === "not_indexed" && <p>Folder linked, not indexed yet.</p>}
              {status.kind === "unavailable" && <p>The linked folder is unavailable.</p>}
              {readyOrEmpty && (
                <div className="knowledge-meta">
                  <p>{countLabel}</p>
                  <time aria-label="Last indexed" dateTime={new Date(status.indexedAt).toISOString()}>
                    Last indexed {new Date(status.indexedAt).toLocaleString()}
                  </time>
                  {status.skippedCount > 0 && <p>{status.skippedCount} {status.skippedCount === 1 ? "item" : "items"} skipped.</p>}
                </div>
              )}
              {!archived && (
                <div className="knowledge-actions">
                  {status.kind !== "unavailable" && <button className={`button ${readyOrEmpty ? "button-secondary" : "button-primary"}`} type="button" disabled={isBusy} onClick={() => void index()}>{readyOrEmpty ? "Reindex" : "Index folder"}</button>}
                  <button className="button button-secondary" type="button" disabled={isBusy} onClick={() => setConfirm("replace")}>Replace folder</button>
                  <button className="button button-ghost" type="button" disabled={isBusy} onClick={() => setConfirm("unlink")}>Unlink folder</button>
                </div>
              )}
            </div>
          )}
          {archived && <p className="knowledge-muted">Archived project: folder settings and indexing are read-only.</p>}
          {busy === "index" && <p role="status">Indexing folder…</p>}
          {failure && (
            <div className="knowledge-alert">
              <p role="alert">{retained ? `Reindex failed. Keeping the date and results from the previous index. ${errorText}` : errorText}</p>
              {failure.action === "status" && <button className="button button-secondary" type="button" onClick={() => void act("status", () => port.knowledgeStatus(projectId), setStatus)}>Retry</button>}
              {failure.action === "index" && !archived && status?.kind !== "unavailable" && <button className="button button-secondary" type="button" onClick={() => void index()}>Retry</button>}
            </div>
          )}
          {available && (
            <div className="knowledge-search">
              <label htmlFor="knowledge-search">Search notes in {projectName}</label>
              <input id="knowledge-search" type="search" ref={input} value={query} placeholder="Search the local index…" spellCheck={false} autoCorrect="off" autoCapitalize="off" autoComplete="off" onChange={(event) => {
                setQuery(event.currentTarget.value);
                setFailure((previous) => previous?.action === "search" ? null : previous);
              }} />
              {term && loading && !hits && <p role="status">Searching notes…</p>}
              {term && hits?.length === 0 && !loading && <p role="status">No matching notes.</p>}
              {!!term && !!hits?.length && (
                <ul className="knowledge-results" aria-label="Search results">
                  {hits.map((hit) => (
                    <li key={hit.id}>
                      <button type="button" disabled={isBusy} ref={(el) => { if (el) hitButtons.current.set(hit.id, el); else hitButtons.current.delete(hit.id); }} onClick={() => void read(hit.id)}>{hit.title}</button>
                      <p className="knowledge-path">{hit.relativePath}</p>
                      {hit.heading && <p className="knowledge-result-heading">{hit.heading}</p>}
                      <p className="knowledge-snippet">{hit.snippet}</p>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </>
      )}
      {confirm && (
        <Modal title={confirm === "replace" ? "Replace linked folder?" : "Unlink folder?"} busy={isBusy} onDismiss={() => setConfirm(null)} subtitle="Only the local index is discarded. Your source files are not changed.">
          <div className="modal-actions">
            <button type="button" data-autofocus className="button button-secondary" onClick={() => setConfirm(null)}>Cancel</button>
            <button type="button" className="button button-primary" onClick={() => {
              setConfirm(null);
              if (confirm === "replace") void link(); else void unlink();
            }}>{confirm === "replace" ? "Choose replacement folder" : "Unlink folder"}</button>
          </div>
        </Modal>
      )}
    </section>
  );
}
