import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import type { WorkbenchPort } from "./port/types";
import { App } from "./ui/App";
import "./styles.css";

/** The desktop app talks to the Rust core; any plain browser gets fictitious fixtures. */
async function createPort(): Promise<WorkbenchPort> {
  if (isTauri()) {
    const { createTauriPort } = await import("./port/tauri");
    return createTauriPort();
  }
  const { createFixturePort } = await import("./port/fixtures");
  return createFixturePort(new URLSearchParams(window.location.search).get("fixtures"));
}

const container = document.getElementById("root");
if (!container) throw new Error("Missing #root element");
const root = createRoot(container);

void createPort().then((port) =>
  root.render(
    <StrictMode>
      <App port={port} />
    </StrictMode>,
  ),
);
