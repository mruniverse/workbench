import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page } from "@playwright/test";

/** Mirrors the fixture adapter's test hook (`window.__workbenchFixtures`). */
type FixtureCommand =
  | "list_projects"
  | "get_project"
  | "create_project"
  | "update_project"
  | "add_checkpoint"
  | "list_events"
  | "get_ui_state"
  | "set_ui_state";
type ErrorCode = "validation" | "not_found" | "storage";

declare global {
  interface Window {
    __workbenchFixtures?: { failNext(command: FixtureCommand, code?: ErrorCode): void };
  }
}

/** Dashboard order of the sample fixtures: blocked first, then least recently updated. */
export const SAMPLE_ORDER = [
  "Trail Map Redesign",
  "Field Notes App",
  "Garden Sensor Logger",
  "Recipe Scaler CLI",
  "Portfolio Website",
];

export async function openApp(page: Page, scenario: "sample" | "empty" = "sample") {
  await page.goto(scenario === "empty" ? "/?fixtures=empty" : "/");
  await expect(page.locator("h1").first()).toBeVisible();
}

export async function failNext(page: Page, command: FixtureCommand, code: ErrorCode = "storage") {
  await page.evaluate(([c, k]) => window.__workbenchFixtures?.failNext(c, k), [command, code] as const);
}

export function main(page: Page): Locator {
  return page.getByRole("main");
}

export function dashboardCards(page: Page): Locator {
  return main(page).getByRole("list", { name: "Projects" }).getByRole("listitem");
}

export async function dashboardOrder(page: Page): Promise<string[]> {
  return dashboardCards(page).getByRole("heading", { level: 2 }).allInnerTexts();
}

export function projectList(page: Page): Locator {
  return main(page).getByRole("list", { name: /projects$/ });
}

export function resumeHeader(page: Page): Locator {
  return main(page).locator("section.resume");
}

export function activityItems(page: Page): Locator {
  return main(page).getByRole("list", { name: "Activity, newest first" }).getByRole("listitem");
}

export async function openProject(page: Page, name: string) {
  await main(page).getByRole("button", { name, exact: true }).click();
  await expect(page.getByRole("heading", { level: 2, name })).toBeVisible();
}

export async function goTo(page: Page, view: "Dashboard" | "Projects") {
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: view }).click();
  await expect(page.getByRole("heading", { level: 1, name: view })).toBeVisible();
}

/** WCAG 2.x A/AA rules only; best-practice findings are reviewed separately. */
export async function expectNoAxeViolations(page: Page) {
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  const summary = results.violations.map(
    (violation) => `${violation.id}: ${violation.nodes.map((node) => node.target.join(" ")).join(" | ")}`,
  );
  expect(summary).toEqual([]);
}
