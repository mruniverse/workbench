import { useRef, type KeyboardEvent, type ReactNode } from "react";
import { STATUS_LABEL, formatDate } from "../domain/format";
import type { ErrorCode } from "../port/errors";
import { PROJECT_TABS, type Project, type ProjectDetail, type ProjectEvent, type ProjectTab, type WorkbenchPort } from "../port/types";
import { EmptyProjects } from "./Dashboard";
import { KnowledgePanel } from "./Knowledge";
import {
  ArchiveIcon,
  ArrowLeftIcon,
  CheckpointIcon,
  FlagIcon,
  PencilIcon,
  PlusIcon,
  RestoreIcon,
  SwapIcon,
} from "./Icons";
import { BlockedBadge, ClampText, StatusBadge, Timestamp } from "./primitives";

export type Loadable<T> =
  | { state: "idle" }
  | { state: "loading" }
  | { state: "error"; code: ErrorCode }
  | { state: "ready"; value: T };

export type ListFilter = "current" | "archived";

function LoadError({ what, onRetry }: { what: string; onRetry: () => void }) {
  return (
    <div className="inline-error" role="alert">
      <p>Couldn’t load {what}. Nothing was changed.</p>
      <button type="button" className="button button-small" onClick={onRetry}>
        Try again
      </button>
    </div>
  );
}

export function ProjectList({
  filter,
  onFilter,
  projects,
  currentCount,
  selectedId,
  onSelect,
  onCreate,
  onRetry,
}: {
  filter: ListFilter;
  onFilter: (filter: ListFilter) => void;
  projects: Loadable<Project[]>;
  currentCount: number;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onCreate: () => void;
  onRetry: () => void;
}) {
  return (
    <div className="list-pane">
      <header className="list-header">
        <h1 id="page-heading" tabIndex={-1}>
          Projects
        </h1>
        <button type="button" className="button button-primary button-small" onClick={onCreate}>
          <PlusIcon />
          New project
        </button>
      </header>
      <div className="filter" role="group" aria-label="Show projects">
        <button type="button" aria-pressed={filter === "current"} onClick={() => onFilter("current")}>
          Current <span className="filter-count">{currentCount}</span>
        </button>
        <button type="button" aria-pressed={filter === "archived"} onClick={() => onFilter("archived")}>
          Archived
        </button>
      </div>
      <div className="list-scroll">
        {projects.state === "loading" && (
          <p className="list-message" role="status">
            Loading projects…
          </p>
        )}
        {projects.state === "error" && <LoadError what="projects" onRetry={onRetry} />}
        {projects.state === "ready" && projects.value.length === 0 && (
          filter === "current" ? (
            <EmptyProjects onCreate={onCreate} />
          ) : (
            <p className="list-message">No archived projects. Archive a project to hide it from the Dashboard.</p>
          )
        )}
        {projects.state === "ready" && projects.value.length > 0 && (
          <ul className="project-list" aria-label={filter === "current" ? "Current projects" : "Archived projects"}>
            {projects.value.map((project) => (
              <li key={project.id}>
                <button
                  type="button"
                  id={`project-item-${project.id}`}
                  className="project-row"
                  aria-current={project.id === selectedId ? "true" : undefined}
                  onClick={() => onSelect(project.id)}
                >
                  <span className="row-name">{project.name}</span>
                  <span className="badges">
                    <StatusBadge status={project.status} />
                    {project.blocked && <BlockedBadge />}
                  </span>
                  {project.nextStep && <span className="row-next">{project.nextStep}</span>}
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

function ResumeHeader({
  project,
  now,
  narrow,
  onBack,
  onEdit,
  onCheckpoint,
  onArchive,
  onRestore,
}: {
  project: ProjectDetail;
  now: number;
  narrow: boolean;
  onBack: () => void;
  onEdit: () => void;
  onCheckpoint: () => void;
  onArchive: () => void;
  onRestore: () => void;
}) {
  const checkpoint = project.lastCheckpoint;
  return (
    <section className="resume" aria-labelledby="project-heading">
      {narrow && (
        <button type="button" className="back-button" onClick={onBack}>
          <ArrowLeftIcon />
          All projects
        </button>
      )}
      <div className="resume-top">
        <div className="resume-title">
          <h2 id="project-heading" tabIndex={-1}>
            {project.name}
          </h2>
          <div className="badges">
            <StatusBadge status={project.status} />
            {project.blocked && <BlockedBadge />}
            {project.archived && <span className="badge badge-archived">Archived</span>}
          </div>
          <p className="resume-meta">
            Updated <Timestamp at={project.updatedAt} now={now} /> · Created {formatDate(project.createdAt)}
          </p>
        </div>
        <div className="resume-actions">
          {project.archived ? (
            <button type="button" className="button button-primary" onClick={onRestore}>
              <RestoreIcon />
              Restore
            </button>
          ) : (
            <>
              <button type="button" className="button button-primary" onClick={onCheckpoint}>
                <FlagIcon />
                Add checkpoint
              </button>
              <button type="button" className="button" onClick={onEdit}>
                <PencilIcon />
                Edit
              </button>
              <button type="button" className="button button-ghost" onClick={onArchive}>
                <ArchiveIcon />
                Archive
              </button>
            </>
          )}
        </div>
      </div>
      {project.archived && (
        <p className="archived-note">This project is archived and hidden from the Dashboard. Restore it to keep working on it.</p>
      )}

      <div className="resume-grid">
        <div className="resume-block resume-next">
          <h3 className="block-label">Next step</h3>
          {project.nextStep ? (
            <ClampText key={project.nextStep} id="resume-next-step" text={project.nextStep} lines={3} label="Next step" className="next-text" />
          ) : (
            <p className="muted">No next step yet. Add one when you save a checkpoint or edit the project.</p>
          )}
        </div>
        <div className={`resume-block resume-blocker${project.blocked ? " is-blocked" : ""}`}>
          <h3 className="block-label">Blocker</h3>
          {project.blocker ? (
            <>
              <ClampText key={project.blocker} id="resume-blocker" text={project.blocker} lines={3} label="Blocker" />
              {!project.blocked && <p className="block-note">Not counted as blocked while the project is done.</p>}
            </>
          ) : (
            <p className="muted">Nothing is blocking this project.</p>
          )}
        </div>
        <div className="resume-block resume-checkpoint">
          <h3 className="block-label">
            Last checkpoint
            {checkpoint && (
              <span className="block-when">
                <Timestamp at={checkpoint.createdAt} now={now} withDate />
              </span>
            )}
          </h3>
          {checkpoint ? (
            <ClampText key={checkpoint.id} id="resume-checkpoint" text={checkpoint.text} lines={6} label="Last checkpoint" />
          ) : (
            <p className="muted">No checkpoints yet. Add one to record where you left off.</p>
          )}
        </div>
      </div>
    </section>
  );
}

function ActivityPanel({ events, now, onRetry }: { events: Loadable<ProjectEvent[]>; now: number; onRetry: () => void }) {
  if (events.state === "loading" || events.state === "idle") {
    return (
      <p className="panel-message" role="status">
        Loading activity…
      </p>
    );
  }
  if (events.state === "error") return <LoadError what="activity" onRetry={onRetry} />;
  if (events.value.length === 0) {
    return <p className="panel-message">No activity yet. Checkpoints and status changes will appear here.</p>;
  }
  return (
    <ol className="timeline" aria-label="Activity, newest first">
      {events.value.map((event) => (
        <li key={event.id} className={`timeline-item kind-${event.kind}`}>
          <span className="timeline-marker">{event.kind === "checkpoint" ? <CheckpointIcon /> : <SwapIcon />}</span>
          <div className="timeline-body">
            <p className="timeline-title">
              {event.kind === "checkpoint" ? (
                <span>Checkpoint</span>
              ) : (
                <span>
                  Status changed from <strong>{STATUS_LABEL[event.from]}</strong> to <strong>{STATUS_LABEL[event.to]}</strong>
                </span>
              )}
              <span className="timeline-time">
                <Timestamp at={event.createdAt} now={now} withDate />
              </span>
            </p>
            {event.kind === "checkpoint" && (
              <ClampText id={`event-${event.id}`} text={event.text} lines={4} label="Checkpoint" />
            )}
          </div>
        </li>
      ))}
    </ol>
  );
}

const TAB_LABEL: Record<ProjectTab, string> = { activity: "Activity", knowledge: "Knowledge" };

function ProjectTabs({
  tab,
  onTab,
  activity,
  project,
  knowledgePort,
}: {
  tab: ProjectTab;
  project: Project;
  knowledgePort: WorkbenchPort;
  onTab: (tab: ProjectTab) => void;
  activity: ReactNode;
}) {
  const tabRefs = useRef<Partial<Record<ProjectTab, HTMLButtonElement | null>>>({});

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = PROJECT_TABS.indexOf(tab);
    const target = {
      ArrowRight: PROJECT_TABS[(index + 1) % PROJECT_TABS.length],
      ArrowLeft: PROJECT_TABS[(index - 1 + PROJECT_TABS.length) % PROJECT_TABS.length],
      Home: PROJECT_TABS[0],
      End: PROJECT_TABS[PROJECT_TABS.length - 1],
    }[event.key];
    if (!target) return;
    event.preventDefault();
    onTab(target);
    tabRefs.current[target]?.focus();
  };

  return (
    <div className="tabs">
      <div className="tablist" role="tablist" aria-label="Project sections" onKeyDown={onKeyDown}>
        {PROJECT_TABS.map((key) => (
          <button
            key={key}
            ref={(element) => {
              tabRefs.current[key] = element;
            }}
            type="button"
            role="tab"
            id={`tab-${key}`}
            aria-selected={tab === key}
            aria-controls={`panel-${key}`}
            tabIndex={tab === key ? 0 : -1}
            onClick={() => onTab(key)}
          >
            {TAB_LABEL[key]}
          </button>
        ))}
      </div>
      <div className="tabpanel" role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`}>
        {tab === "activity" ? activity : <KnowledgePanel key={project.id} projectId={project.id} projectName={project.name} archived={project.archived} port={knowledgePort} />}
      </div>
    </div>
  );
}

export function ProjectDetailPane({
  knowledgePort,
  detail,
  events,
  tab,
  now,
  narrow,
  hasProjects,
  onTab,
  onBack,
  onRetry,
  onEdit,
  onCheckpoint,
  onArchive,
  onRestore,
}: {
  knowledgePort: WorkbenchPort;
  detail: Loadable<ProjectDetail>;
  events: Loadable<ProjectEvent[]>;
  tab: ProjectTab;
  now: number;
  narrow: boolean;
  hasProjects: boolean;
  onTab: (tab: ProjectTab) => void;
  onBack: () => void;
  onRetry: () => void;
  onEdit: () => void;
  onCheckpoint: () => void;
  onArchive: () => void;
  onRestore: () => void;
}) {
  return (
    <div className="detail-pane">
      {detail.state === "idle" && (
        <div className="detail-empty">
          <p>{hasProjects ? "Select a project to see where you left off." : "Your projects will appear here."}</p>
        </div>
      )}
      {detail.state === "loading" && (
        <p className="panel-message" role="status">
          Loading project…
        </p>
      )}
      {detail.state === "error" && <LoadError what="this project" onRetry={onRetry} />}
      {detail.state === "ready" && (
        <>
          <ResumeHeader
            project={detail.value}
            now={now}
            narrow={narrow}
            onBack={onBack}
            onEdit={onEdit}
            onCheckpoint={onCheckpoint}
            onArchive={onArchive}
            onRestore={onRestore}
          />
          <ProjectTabs project={detail.value} knowledgePort={knowledgePort} tab={tab} onTab={onTab} activity={<ActivityPanel events={events} now={now} onRetry={onRetry} />} />
        </>
      )}
    </div>
  );
}
