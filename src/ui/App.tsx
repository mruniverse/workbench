import { useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { toPortError } from "../port/errors";
import {
  DEFAULT_UI_STATE,
  type Project,
  type ProjectDetail,
  type ProjectEvent,
  type ProjectInput,
  type ProjectPatch,
  type ProjectTab,
  type UiState,
  type View,
  type WorkbenchPort,
} from "../port/types";
import { Dashboard } from "./Dashboard";
import { CheckpointDialog, ProjectFormDialog } from "./forms";
import { GridIcon, ListIcon, LogoMark } from "./Icons";
import { ProjectDetailPane, ProjectList, type ListFilter, type Loadable } from "./Projects";

const NARROW_QUERY = "(max-width: 760px)";

function useMediaQuery(query: string): boolean {
  return useSyncExternalStore(
    (onChange) => {
      const list = window.matchMedia(query);
      list.addEventListener("change", onChange);
      return () => list.removeEventListener("change", onChange);
    },
    () => window.matchMedia(query).matches,
  );
}

type DialogState = { kind: "create" } | { kind: "edit"; project: ProjectDetail } | { kind: "checkpoint"; project: ProjectDetail } | null;

/** Fields whose value differs from the stored project; an empty patch means nothing to save. */
function changedFields(project: Project, input: ProjectInput): ProjectPatch {
  const patch: ProjectPatch = {};
  if (input.name !== project.name) patch.name = input.name;
  if (input.status !== project.status) patch.status = input.status;
  if ((input.nextStep ?? "") !== (project.nextStep ?? "")) patch.nextStep = input.nextStep ?? "";
  if ((input.blocker ?? "") !== (project.blocker ?? "")) patch.blocker = input.blocker ?? "";
  return patch;
}

export function App({ port }: { port: WorkbenchPort }) {
  const narrow = useMediaQuery(NARROW_QUERY);
  const [boot, setBoot] = useState<"loading" | "ready" | "error">("loading");
  const [ui, setUi] = useState<UiState>(DEFAULT_UI_STATE);
  const [current, setCurrent] = useState<Loadable<Project[]>>({ state: "loading" });
  const [archived, setArchived] = useState<Loadable<Project[]>>({ state: "idle" });
  const [filter, setFilter] = useState<ListFilter>("current");
  const [detail, setDetail] = useState<Loadable<ProjectDetail>>({ state: "idle" });
  const [events, setEvents] = useState<Loadable<ProjectEvent[]>>({ state: "idle" });
  const [step, setStep] = useState<"list" | "detail">("list");
  const [dialog, setDialog] = useState<DialogState>(null);
  const [toast, setToast] = useState<{ id: number; text: string } | null>(null);
  const pendingFocus = useRef<string | null>(null);
  const detailRequest = useRef(0);

  const notify = useCallback((text: string) => setToast({ id: Date.now(), text }), []);
  const requestFocus = (elementId: string) => {
    pendingFocus.current = elementId;
  };

  // Focus moves once the requested element has rendered (detail may still be loading).
  useLayoutEffect(() => {
    if (!pendingFocus.current) return;
    const element = document.getElementById(pendingFocus.current);
    if (element) {
      element.focus();
      pendingFocus.current = null;
    }
  });

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 5000);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const bootstrap = useCallback(async () => {
    setBoot("loading");
    try {
      const [saved, list] = await Promise.all([port.getUiState(), port.listProjects({ archived: false })]);
      let restored = saved;
      if (saved.selectedProjectId) {
        // An archived or missing selection reopens on the Dashboard.
        const valid = await port.getProject(saved.selectedProjectId).then(
          (project) => !project.archived,
          (error) => {
            if (toPortError(error).code === "not_found") return false;
            throw error;
          },
        );
        if (!valid) restored = { ...saved, view: "dashboard", selectedProjectId: null };
      }
      setCurrent({ state: "ready", value: list });
      setUi(restored);
      setStep(restored.selectedProjectId ? "detail" : "list");
      setBoot("ready");
    } catch {
      setBoot("error");
    }
  }, [port]);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  useEffect(() => {
    if (boot !== "ready") return;
    port.setUiState(ui).catch(() => notify("Couldn’t remember this view for next time."));
  }, [boot, ui, port, notify]);

  const loadDetail = useCallback(
    async (id: string, quiet: boolean) => {
      const request = ++detailRequest.current;
      const isCurrent = () => request === detailRequest.current;
      if (!quiet) {
        setDetail({ state: "loading" });
        setEvents({ state: "loading" });
      }
      try {
        const project = await port.getProject(id);
        if (isCurrent()) setDetail({ state: "ready", value: project });
      } catch (error) {
        if (!isCurrent()) return;
        const code = toPortError(error).code;
        if (code === "not_found") {
          setUi((state) => ({ ...state, selectedProjectId: null }));
          notify("That project no longer exists.");
        } else {
          setDetail({ state: "error", code });
        }
        return;
      }
      try {
        const list = await port.listEvents(id);
        if (isCurrent()) setEvents({ state: "ready", value: list });
      } catch (error) {
        if (isCurrent()) setEvents({ state: "error", code: toPortError(error).code });
      }
    },
    [port, notify],
  );

  useEffect(() => {
    if (boot !== "ready") return;
    if (ui.selectedProjectId) void loadDetail(ui.selectedProjectId, false);
    else {
      detailRequest.current += 1;
      setDetail({ state: "idle" });
      setEvents({ state: "idle" });
    }
  }, [boot, ui.selectedProjectId, loadDetail]);

  const loadList = useCallback(
    async (which: ListFilter) => {
      const set = which === "current" ? setCurrent : setArchived;
      try {
        set({ state: "ready", value: await port.listProjects({ archived: which === "archived" }) });
      } catch (error) {
        set({ state: "error", code: toPortError(error).code });
      }
    },
    [port],
  );

  useEffect(() => {
    if (boot === "ready" && filter === "archived" && archived.state === "idle") {
      setArchived({ state: "loading" });
      void loadList("archived");
    }
  }, [boot, filter, archived.state, loadList]);

  /** Reloads everything a write can affect; a failed reload keeps the previous data on screen. */
  const refresh = useCallback(async () => {
    await loadList("current");
    if (archived.state !== "idle" || filter === "archived") await loadList("archived");
    if (ui.selectedProjectId) await loadDetail(ui.selectedProjectId, true);
  }, [loadList, loadDetail, archived.state, filter, ui.selectedProjectId]);

  const navigate = (view: View) => {
    setUi((state) => ({ ...state, view }));
    setStep("list");
    requestFocus("page-heading");
  };

  const openProject = (id: string) => {
    setFilter("current");
    setUi((state) => ({ ...state, view: "projects", selectedProjectId: id }));
    setStep("detail");
    requestFocus("project-heading");
  };

  const selectProject = (id: string) => {
    setUi((state) => ({ ...state, selectedProjectId: id }));
    if (narrow) {
      setStep("detail");
      requestFocus("project-heading");
    }
  };

  const backToList = () => {
    setStep("list");
    if (ui.selectedProjectId) requestFocus(`project-item-${ui.selectedProjectId}`);
  };

  const setTab = (tab: ProjectTab) => setUi((state) => ({ ...state, tab }));

  const setArchivedFlag = async (project: ProjectDetail, archivedFlag: boolean) => {
    try {
      await port.updateProject(project.id, { archived: archivedFlag });
    } catch {
      notify(archivedFlag ? "Couldn’t archive the project. Nothing changed." : "Couldn’t restore the project. Nothing changed.");
      return;
    }
    setFilter(archivedFlag ? "archived" : "current");
    if (archived.state === "idle") setArchived({ state: "loading" });
    notify(archivedFlag ? "Project archived. It’s hidden from the Dashboard." : "Project restored.");
    requestFocus("project-heading");
    await loadList("current");
    await loadList("archived");
    await loadDetail(project.id, true);
  };

  const submitCreate = async (input: ProjectInput) => {
    const project = await port.createProject(input);
    setDialog(null);
    notify("Project created.");
    openProject(project.id);
    await loadList("current");
  };

  const submitEdit = async (project: ProjectDetail, input: ProjectInput) => {
    const patch = changedFields(project, input);
    if (Object.keys(patch).length > 0) await port.updateProject(project.id, patch);
    setDialog(null);
    if (Object.keys(patch).length === 0) return;
    notify("Changes saved.");
    await refresh();
  };

  const submitCheckpoint = async (project: ProjectDetail, input: { text: string; nextStep?: string }) => {
    await port.addCheckpoint({ projectId: project.id, ...input });
    setDialog(null);
    notify("Checkpoint saved.");
    await refresh();
  };

  const currentList = current.state === "ready" ? current.value : [];
  // Until the newly selected project arrives, never show (or focus) the previous one.
  const shownDetail: Loadable<ProjectDetail> =
    detail.state === "ready" && detail.value.id !== ui.selectedProjectId ? { state: "loading" } : detail;
  const showList = !narrow || step === "list" || !ui.selectedProjectId;
  const showDetail = !narrow || (step === "detail" && ui.selectedProjectId !== null);

  return (
    <div className={`app${narrow ? " is-narrow" : ""}`}>
      <header className="sidebar">
        <div className="brand">
          <LogoMark />
          <span>Workbench</span>
        </div>
        <nav aria-label="Main" className="nav">
          <button type="button" aria-current={ui.view === "dashboard" ? "page" : undefined} onClick={() => navigate("dashboard")}>
            <GridIcon />
            Dashboard
          </button>
          <button type="button" aria-current={ui.view === "projects" ? "page" : undefined} onClick={() => navigate("projects")}>
            <ListIcon />
            Projects
          </button>
        </nav>
        {port.kind === "fixtures" && (
          <p className="env-note">
            <strong>Browser preview</strong>
            <span>Fictitious data, stored only in this browser.</span>
          </p>
        )}
      </header>

      <main className="main">
        {boot === "loading" && (
          <p className="boot-message" role="status">
            Opening your workspace…
          </p>
        )}
        {boot === "error" && (
          <div className="boot-message" role="alert">
            <h1>Couldn’t open your workspace</h1>
            <p>The local data could not be read. Nothing was changed.</p>
            <button type="button" className="button button-primary" onClick={() => void bootstrap()}>
              Try again
            </button>
          </div>
        )}
        {boot === "ready" && ui.view === "dashboard" && (
          <Dashboard projects={currentList} now={port.now()} onOpen={openProject} onCreate={() => setDialog({ kind: "create" })} />
        )}
        {boot === "ready" && ui.view === "projects" && (
          <div className={`projects-layout${narrow ? ` step-${showDetail ? "detail" : "list"}` : ""}`}>
            {showList && (
              <ProjectList
                filter={filter}
                onFilter={setFilter}
                projects={filter === "current" ? current : archived}
                currentCount={currentList.length}
                selectedId={ui.selectedProjectId}
                onSelect={selectProject}
                onCreate={() => setDialog({ kind: "create" })}
                onRetry={() => void loadList(filter)}
              />
            )}
            {showDetail && (
              <ProjectDetailPane
                knowledgePort={port}
                detail={shownDetail}
                events={events}
                tab={ui.tab}
                now={port.now()}
                narrow={narrow}
                hasProjects={currentList.length > 0}
                onTab={setTab}
                onBack={backToList}
                onRetry={() => ui.selectedProjectId && void loadDetail(ui.selectedProjectId, false)}
                onEdit={() => shownDetail.state === "ready" && setDialog({ kind: "edit", project: shownDetail.value })}
                onCheckpoint={() =>
                  shownDetail.state === "ready" && setDialog({ kind: "checkpoint", project: shownDetail.value })
                }
                onArchive={() => shownDetail.state === "ready" && void setArchivedFlag(shownDetail.value, true)}
                onRestore={() => shownDetail.state === "ready" && void setArchivedFlag(shownDetail.value, false)}
              />
            )}
          </div>
        )}
      </main>

      <div className="toast-region" role="status" aria-live="polite">
        {toast && (
          <div key={toast.id} className="toast">
            {toast.text}
          </div>
        )}
      </div>

      {dialog?.kind === "create" && <ProjectFormDialog onSubmit={submitCreate} onDismiss={() => setDialog(null)} />}
      {dialog?.kind === "edit" && (
        <ProjectFormDialog
          project={dialog.project}
          onSubmit={(input) => submitEdit(dialog.project, input)}
          onDismiss={() => setDialog(null)}
        />
      )}
      {dialog?.kind === "checkpoint" && (
        <CheckpointDialog
          project={dialog.project}
          onSubmit={(input) => submitCheckpoint(dialog.project, input)}
          onDismiss={() => setDialog(null)}
        />
      )}
    </div>
  );
}
