import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, openApp, openProject, projectList } from "./support";

const project = "Field Notes App";
const fixtureProjectId = "p-01";

async function showKnowledge(page: Page) {
  await openApp(page);
  await openProject(page, project);
  await page.getByRole("tab", { name: "Knowledge" }).click();
  return page.getByRole("tabpanel", { name: "Knowledge" });
}

async function indexed(page: Page) {
  const panel = await showKnowledge(page);
  await panel.getByRole("button", { name: "Choose folder" }).click();
  await panel.getByRole("button", { name: "Index folder" }).click();
  await expect(panel.getByText("1 note indexed.")).toBeVisible();
  await panel.getByRole("searchbox", { name: `Search notes in ${project}` }).fill("release");
  await expect(panel.getByRole("button", { name: "Release notes", exact: true })).toBeVisible();
  return panel;
}

test("reads an indexed fixture as text, returns focus and refreshes stale sources", async ({ page }) => {
  const panel = await indexed(page);
  const result = panel.getByRole("button", { name: "Release notes", exact: true });
  await expect(panel.getByText("docs/release.md")).toBeVisible();
  await result.focus();
  await page.keyboard.press("Enter");
  await expect(panel.getByRole("heading", { name: "Release notes" })).toBeFocused();
  await expect(panel.locator("pre")).toContainText("<img src=placeholder>");
  await expect(panel.locator("pre img")).toHaveCount(0);
  await panel.getByRole("button", { name: "Back to results" }).click();
  await expect(result).toBeFocused();
  await expect(panel.getByRole("searchbox")).toHaveValue("release");
  await expect(panel.getByRole("searchbox")).toHaveAttribute("spellcheck", "false");
  await expect(panel.getByRole("searchbox")).toHaveAttribute("autocorrect", "off");

  await page.evaluate((id) => window.__workbenchFixtures?.setKnowledgeSource(id, "# Release notes\n\nNew release guidance."), fixtureProjectId);
  await result.click();
  await expect(panel.getByRole("alert")).toContainText("This note changed");
  await panel.getByRole("button", { name: "Reindex", exact: true }).click();
  await expect(panel.getByText("New release guidance.")).toBeVisible();
  await page.evaluate((id) => window.__workbenchFixtures?.setKnowledgeSource(id, null), fixtureProjectId);
  await result.click();
  await expect(panel.getByRole("alert")).toContainText("This note changed");
  await panel.getByRole("button", { name: "Reindex", exact: true }).click();
  await expect(panel.getByText("No Markdown notes found.")).toBeVisible();
  await expect(result).toHaveCount(0);
  await expectNoAxeViolations(page);
});

test("a reindex error preserves the date and results until Retry succeeds", async ({ page }) => {
  const panel = await indexed(page);
  const timestamp = panel.getByLabel("Last indexed");
  const previous = await timestamp.getAttribute("datetime");
  expect(previous).toBeTruthy();
  await page.evaluate((id) => {
    window.__workbenchFixtures?.setKnowledgeSource(id, "# Release notes\n\nNew release guidance.");
    window.__workbenchFixtures?.failNext("reindex_knowledge");
  }, fixtureProjectId);
  await panel.getByRole("button", { name: "Reindex", exact: true }).click();
  await expect(panel.getByRole("alert")).toContainText("previous index");
  await expect(timestamp).toHaveAttribute("datetime", previous!);
  await expect(panel.getByText(/Check the release checklist/)).toBeVisible();
  await panel.getByRole("button", { name: "Retry" }).click();
  await expect(panel.getByText("New release guidance.")).toBeVisible();
  await expect(timestamp).not.toHaveAttribute("datetime", previous!);
});

test("narrow view keeps results and focus when a replacement is cancelled, then unlinks only on confirmation", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 730 });
  const panel = await indexed(page);
  const replace = panel.getByRole("button", { name: "Replace folder" });
  await replace.click();
  let dialog = page.getByRole("dialog", { name: "Replace linked folder?" });
  await expect(dialog.getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(replace).toBeFocused();

  await page.evaluate(() => window.__workbenchFixtures?.cancelNextFolderChoice());
  await replace.click();
  await dialog.getByRole("button", { name: "Choose replacement folder" }).click();
  await expect(panel.getByRole("searchbox")).toHaveValue("release");
  await expect(panel.getByRole("button", { name: "Release notes", exact: true })).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(375);

  await panel.getByRole("button", { name: "Unlink folder" }).click();
  dialog = page.getByRole("dialog", { name: "Unlink folder?" });
  await dialog.getByRole("button", { name: "Unlink folder" }).click();
  await expect(panel.getByRole("button", { name: "Choose folder" })).toBeVisible();
  await expect(panel.getByRole("searchbox")).toHaveCount(0);
});

test("switching projects does not reuse the other project's Knowledge results", async ({ page }) => {
  const panel = await indexed(page);
  await projectList(page).getByRole("button", { name: /Trail Map Redesign/ }).click();
  await page.getByRole("tab", { name: "Knowledge" }).click();
  await expect(panel.getByRole("button", { name: "Choose folder" })).toBeVisible();
  await expect(panel.getByRole("button", { name: "Release notes", exact: true })).toHaveCount(0);
  await expect(panel.getByRole("searchbox")).toHaveCount(0);
});
