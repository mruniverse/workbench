import { expect, test } from "@playwright/test";
import { expectNoAxeViolations, failNext, goTo, openApp, openProject } from "./support";

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(`Accessibility (${colorScheme})`, () => {
    test.use({ colorScheme });

    test("dashboard and empty state pass axe", async ({ page }) => {
      await openApp(page);
      await expectNoAxeViolations(page);
      await page.evaluate(() => localStorage.clear());
      await openApp(page, "empty");
      await expect(page.getByRole("heading", { name: "No projects yet" })).toBeVisible();
      await expectNoAxeViolations(page);
    });

    test("project detail, both tabs, expanded text and archived view pass axe", async ({ page }) => {
      await openApp(page);
      await openProject(page, "Field Notes App");
      await expectNoAxeViolations(page);
      await page.getByRole("button", { name: "Show more: Last checkpoint" }).click();
      await page.getByRole("tab", { name: "Knowledge" }).click();
      await expectNoAxeViolations(page);
      await page.getByRole("button", { name: "Archive", exact: true }).click();
      await expect(page.getByRole("button", { name: "Restore" })).toBeVisible();
      await expectNoAxeViolations(page);
    });

    test("dialogs with field errors and a save failure pass axe", async ({ page }) => {
      await openApp(page);
      await page.getByRole("button", { name: "New project" }).click();
      const form = page.getByRole("dialog", { name: "New project" });
      await form.getByRole("button", { name: "Create project" }).click();
      await expect(form.getByText("Enter a project name.")).toBeVisible();
      await expectNoAxeViolations(page);
      await form.getByRole("button", { name: "Cancel" }).click();

      await openProject(page, "Trail Map Redesign");
      await page.getByRole("button", { name: "Add checkpoint" }).click();
      const dialog = page.getByRole("dialog", { name: "Add checkpoint" });
      await dialog.getByRole("textbox", { name: "Checkpoint" }).fill("Draft that will fail once.");
      await failNext(page, "add_checkpoint");
      await dialog.getByRole("button", { name: "Save checkpoint" }).click();
      await expect(dialog.getByRole("alert")).not.toBeEmpty();
      await expectNoAxeViolations(page);
    });
  });
}

test.describe("Keyboard", () => {
  test("dialogs take focus, keep it inside, and return it on Escape", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Recipe Scaler CLI");
    const trigger = page.getByRole("button", { name: "Add checkpoint" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Add checkpoint" });
    await expect(dialog.getByRole("textbox", { name: "Checkpoint" })).toBeFocused();

    for (let i = 0; i < 6; i += 1) {
      await page.keyboard.press("Tab");
      const inside = await dialog.evaluate((el) => el.contains(document.activeElement) || document.activeElement === document.body);
      expect(inside).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
  });

  test("tabs follow the arrow keys and the choice is kept", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Field Notes App");
    const activity = page.getByRole("tab", { name: "Activity" });
    const knowledge = page.getByRole("tab", { name: "Knowledge" });
    await activity.focus();
    await page.keyboard.press("ArrowRight");
    await expect(knowledge).toBeFocused();
    await expect(knowledge).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("tabpanel", { name: "Knowledge" })).toBeVisible();
    await page.keyboard.press("Home");
    await expect(activity).toBeFocused();
    await expect(activity).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("End");
    await expect(knowledge).toHaveAttribute("aria-selected", "true");
    await expect(knowledge).toHaveAttribute("tabindex", "0");
    await expect(activity).toHaveAttribute("tabindex", "-1");
  });

  test("navigation moves focus to the page heading", async ({ page }) => {
    await openApp(page);
    await goTo(page, "Projects");
    await expect(page.getByRole("heading", { level: 1, name: "Projects" })).toBeFocused();
    await goTo(page, "Dashboard");
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeFocused();
  });
});
