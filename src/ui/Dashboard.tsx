import type { Project } from "../port/types";
import { PlusIcon } from "./Icons";
import { BlockedBadge, StatusBadge, Timestamp } from "./primitives";

function summary(projects: Project[]): string {
  const blocked = projects.filter((p) => p.blocked).length;
  const total = `${projects.length} ${projects.length === 1 ? "project" : "projects"}`;
  return blocked > 0 ? `${total} · ${blocked} blocked` : total;
}

export function EmptyProjects({ onCreate }: { onCreate: () => void }) {
  return (
    <div className="empty-state">
      <h2>No projects yet</h2>
      <p>Create a project to keep its status, next step and checkpoints in one place, so picking it up again takes seconds.</p>
      <button type="button" className="button button-primary" onClick={onCreate}>
        <PlusIcon />
        Create project
      </button>
    </div>
  );
}

export function Dashboard({
  projects,
  now,
  onOpen,
  onCreate,
}: {
  /** Non-archived projects, already in dashboard order. */
  projects: Project[];
  now: number;
  onOpen: (id: string) => void;
  onCreate: () => void;
}) {
  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1 id="page-heading" tabIndex={-1}>
            Dashboard
          </h1>
          {projects.length > 0 && <p className="page-subtitle">{summary(projects)}</p>}
        </div>
        {projects.length > 0 && (
          <button type="button" className="button button-primary" onClick={onCreate}>
            <PlusIcon />
            New project
          </button>
        )}
      </header>

      {projects.length === 0 ? (
        <EmptyProjects onCreate={onCreate} />
      ) : (
        <>
          <p className="order-note">Blocked projects first, then the ones untouched the longest.</p>
          <ul className="card-grid" aria-label="Projects">
            {projects.map((project) => (
              <li key={project.id} className={`card${project.blocked ? " is-blocked" : ""}`}>
                <div className="card-head">
                  <h2 className="card-title">
                    <button type="button" className="card-link" onClick={() => onOpen(project.id)}>
                      {project.name}
                    </button>
                  </h2>
                  <div className="badges">
                    <StatusBadge status={project.status} />
                    {project.blocked && <BlockedBadge />}
                  </div>
                </div>
                <dl className="card-facts">
                  <div>
                    <dt>Next step</dt>
                    <dd className={project.nextStep ? "clamp clamp-3" : "muted"}>
                      {project.nextStep || "No next step yet"}
                    </dd>
                  </div>
                  {project.blocked && (
                    <div className="card-blocker">
                      <dt>Blocker</dt>
                      <dd className="clamp clamp-2">{project.blocker}</dd>
                    </div>
                  )}
                </dl>
                <p className="card-foot">
                  {project.lastCheckpointAt === null ? (
                    "No checkpoints yet"
                  ) : (
                    <>
                      Last checkpoint <Timestamp at={project.lastCheckpointAt} now={now} withDate />
                    </>
                  )}
                </p>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
