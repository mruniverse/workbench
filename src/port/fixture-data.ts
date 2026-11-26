import type { ProjectEvent, ProjectStatus } from "./types";

/** Fictitious demo data only. Times are relative to a fixed clock. */
export const FIXTURE_NOW = Date.UTC(2026, 10, 20, 14, 30);

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
const ago = (days: number, minutes = 0) => FIXTURE_NOW - days * DAY - minutes * MINUTE;

export interface StoredProject {
  id: string;
  name: string;
  status: ProjectStatus;
  archived: boolean;
  nextStep: string | null;
  blocker: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface FixtureSeed {
  projects: StoredProject[];
  events: ProjectEvent[];
}

export const EMPTY_SEED: FixtureSeed = { projects: [], events: [] };

export const SAMPLE_SEED: FixtureSeed = {
  projects: [
    {
      id: "p-01",
      name: "Field Notes App",
      status: "active",
      archived: false,
      nextStep: "Draft the onboarding copy for the first launch screen.",
      blocker: "Waiting on the design review of the sync settings screen.",
      createdAt: ago(40),
      updatedAt: ago(2, 95),
    },
    {
      id: "p-02",
      name: "Trail Map Redesign",
      status: "paused",
      archived: false,
      nextStep: "Compare two open tile providers on cost and attribution rules.",
      blocker: "Tile provider license terms need confirmation before any public build.",
      createdAt: ago(60),
      updatedAt: ago(9, 30),
    },
    {
      id: "p-03",
      name: "Recipe Scaler CLI",
      status: "active",
      archived: false,
      nextStep: "Add unit conversion between cups, grams and millilitres.",
      blocker: null,
      createdAt: ago(25),
      updatedAt: ago(6, 10),
    },
    {
      id: "p-04",
      name: "Garden Sensor Logger",
      status: "done",
      archived: false,
      nextStep: null,
      blocker: null,
      createdAt: ago(90),
      updatedAt: ago(14),
    },
    {
      id: "p-05",
      name: "Portfolio Website",
      status: "active",
      archived: false,
      nextStep: "Pick a layout for the case study pages.",
      blocker: null,
      createdAt: ago(1, 300),
      updatedAt: ago(1, 120),
    },
    {
      id: "p-06",
      name: "Reading List Sync",
      status: "paused",
      archived: true,
      nextStep: "Decide whether the export format is still worth supporting.",
      blocker: null,
      createdAt: ago(120),
      updatedAt: ago(45),
    },
  ],
  events: [
    { id: "e-01", projectId: "p-01", kind: "status_changed", createdAt: ago(12), from: "paused", to: "active" },
    {
      id: "e-02",
      projectId: "p-01",
      kind: "checkpoint",
      createdAt: ago(5, 200),
      text: "Wired the note list to the local storage layer. Sorting by date works; search is still stubbed.",
    },
    {
      id: "e-03",
      projectId: "p-01",
      kind: "checkpoint",
      createdAt: ago(2, 95),
      text:
        "Moved the sync settings behind a flag until the review lands.\n\n" +
        "Open questions for the review: should conflicts be resolved per note or per folder, " +
        "and is a manual \"sync now\" button enough for the first release? " +
        "Offline edits already queue correctly in the prototype; the retry policy still uses a fixed delay " +
        "and needs backoff before anyone tries it on a flaky connection.",
    },
    { id: "e-04", projectId: "p-02", kind: "status_changed", createdAt: ago(9, 30), from: "active", to: "paused" },
    {
      id: "e-05",
      projectId: "p-02",
      kind: "checkpoint",
      createdAt: ago(9, 40),
      text: "Paused until the tile licensing question is answered. Prototype branch builds and renders offline tiles.",
    },
    {
      id: "e-06",
      projectId: "p-03",
      kind: "checkpoint",
      createdAt: ago(6, 10),
      text:
        "Parser handles fractions such as 1 1/2 and 3/4. Scaling rounds to sensible kitchen units.\n" +
        "Next: conversions between volume and weight need a density table per ingredient; " +
        "start with flour, sugar, butter and water.",
    },
    { id: "e-07", projectId: "p-04", kind: "status_changed", createdAt: ago(14), from: "active", to: "done" },
    {
      id: "e-08",
      projectId: "p-04",
      kind: "checkpoint",
      createdAt: ago(14, 5),
      text: "Logger has run for two weeks without gaps. Wrote the wiring diagram and the calibration notes.",
    },
    {
      id: "e-09",
      projectId: "p-06",
      kind: "checkpoint",
      createdAt: ago(45),
      text: "Exports work for two reading apps. Parking this until there is a real need.",
    },
  ],
};
