import { expect, test } from "@playwright/test";
import { SAMPLE_ORDER, dashboardCards, dashboardOrder, goTo, main, openApp, openProject } from "./support";

test.describe("Dashboard", () => {
  test("lists blocked projects first, then the least recently updated, without archived ones", async ({ page }) => {
    await openApp(page);
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    expect(await dashboardOrder(page)).toEqual(SAMPLE_ORDER);
    await expect(main(page)).not.toContainText("Reading List Sync");
    await expect(main(page).getByText("5 projects · 2 blocked")).toBeVisible();
  });

  test("cards show name, status as text, next step, blocker and last checkpoint date", async ({ page }) => {
    await openApp(page);
    const card = dashboardCards(page).filter({ hasText: "Field Notes App" });
    await expect(card.getByText("Active", { exact: true })).toBeVisible();
    await expect(card.getByText("Blocked", { exact: true })).toBeVisible();
    await expect(card).toContainText("Draft the onboarding copy for the first launch screen.");
    await expect(card).toContainText("Waiting on the design review of the sync settings screen.");
    await expect(card).toContainText("Last checkpoint Nov 18, 2026 · 2 days ago");

    const done = dashboardCards(page).filter({ hasText: "Garden Sensor Logger" });
    await expect(done.getByText("Done", { exact: true })).toBeVisible();
    await expect(done.getByText("Blocked", { exact: true })).toHaveCount(0);

    const fresh = dashboardCards(page).filter({ hasText: "Portfolio Website" });
    await expect(fresh).toContainText("No checkpoints yet");
  });

  test("an edit moves the project to the end; a done project is listed but never blocked", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Trail Map Redesign");
    await page.getByRole("button", { name: "Edit" }).click();
    const dialog = page.getByRole("dialog", { name: "Edit project" });
    await dialog.getByRole("radio", { name: "Done" }).check();
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("status").filter({ hasText: "Changes saved." })).toBeVisible();

    await goTo(page, "Dashboard");
    expect(await dashboardOrder(page)).toEqual([
      "Field Notes App",
      "Garden Sensor Logger",
      "Recipe Scaler CLI",
      "Portfolio Website",
      "Trail Map Redesign",
    ]);
    const card = dashboardCards(page).filter({ hasText: "Trail Map Redesign" });
    await expect(card.getByText("Done", { exact: true })).toBeVisible();
    await expect(card.getByText("Blocked", { exact: true })).toHaveCount(0);
  });

  test("an empty workspace only offers to create a project", async ({ page }) => {
    await openApp(page, "empty");
    await expect(main(page).getByRole("heading", { name: "No projects yet" })).toBeVisible();
    await expect(main(page).getByRole("button")).toHaveText(["Create project"]);

    await main(page).getByRole("button", { name: "Create project" }).click();
    const dialog = page.getByRole("dialog", { name: "New project" });
    await expect(dialog.getByRole("textbox", { name: "Name" })).toBeFocused();
    await dialog.getByRole("textbox", { name: "Name" }).fill("Kitchen Timer");
    await dialog.getByRole("button", { name: "Create project" }).click();

    await expect(page.getByRole("heading", { level: 2, name: "Kitchen Timer" })).toBeFocused();
    await goTo(page, "Dashboard");
    expect(await dashboardOrder(page)).toEqual(["Kitchen Timer"]);
  });

  test("opening a card from the keyboard lands on the project header", async ({ page }) => {
    await openApp(page);
    const cardButton = main(page).getByRole("button", { name: "Recipe Scaler CLI" });
    await cardButton.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "Recipe Scaler CLI" })).toBeFocused();
    await expect(page.getByRole("button", { name: /Recipe Scaler CLI/ }).first()).toHaveAttribute("aria-current", "true");
  });
});
