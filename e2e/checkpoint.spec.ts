import { expect, test } from "@playwright/test";
import { activityItems, dashboardCards, dashboardOrder, failNext, goTo, openApp, openProject, resumeHeader } from "./support";

const NOTE = "Density table drafted for flour and sugar.\nButter still converts by volume only.";

test.describe("Checkpoint", () => {
  test("saves the checkpoint and the next step together", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Recipe Scaler CLI");
    const trigger = page.getByRole("button", { name: "Add checkpoint" });
    await trigger.click();

    const dialog = page.getByRole("dialog", { name: "Add checkpoint" });
    await expect(dialog.getByRole("textbox", { name: "Checkpoint" })).toBeFocused();
    await expect(dialog.getByRole("textbox", { name: "Next step" })).toHaveValue(
      "Add unit conversion between cups, grams and millilitres.",
    );
    await dialog.getByRole("textbox", { name: "Checkpoint" }).fill(NOTE);
    await dialog.getByRole("textbox", { name: "Next step" }).fill("Add a density entry for butter.");
    await dialog.getByRole("button", { name: "Save checkpoint" }).click();

    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
    await expect(page.getByText("Checkpoint saved.")).toBeVisible();
    const header = resumeHeader(page);
    await expect(header).toContainText("Add a density entry for butter.");
    await expect(header).toContainText("Density table drafted for flour and sugar.");
    await expect(activityItems(page)).toHaveCount(2);
    await expect(activityItems(page).first()).toContainText("Butter still converts by volume only.");

    await goTo(page, "Dashboard");
    expect((await dashboardOrder(page)).at(-1)).toBe("Recipe Scaler CLI");
    await expect(dashboardCards(page).filter({ hasText: "Recipe Scaler CLI" })).toContainText(
      "Last checkpoint Nov 20, 2026 · just now",
    );
  });

  test("leaving the next step untouched keeps it", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Trail Map Redesign");
    await page.getByRole("button", { name: "Add checkpoint" }).click();
    const dialog = page.getByRole("dialog", { name: "Add checkpoint" });
    await dialog.getByRole("textbox", { name: "Checkpoint" }).fill("Emailed the tile provider.");
    await dialog.getByRole("button", { name: "Save checkpoint" }).click();
    await expect(dialog).toBeHidden();
    await expect(resumeHeader(page)).toContainText("Compare two open tile providers on cost and attribution rules.");
    await expect(resumeHeader(page)).toContainText("Emailed the tile provider.");
  });

  test("a failed save keeps the draft, records nothing, and a retry saves exactly once", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Field Notes App");
    await expect(activityItems(page)).toHaveCount(3);

    await page.getByRole("button", { name: "Add checkpoint" }).click();
    const dialog = page.getByRole("dialog", { name: "Add checkpoint" });
    await dialog.getByRole("textbox", { name: "Checkpoint" }).fill(NOTE);
    await dialog.getByRole("textbox", { name: "Next step" }).fill("Ping the reviewer on Monday.");
    await failNext(page, "add_checkpoint", "storage");
    await dialog.getByRole("button", { name: "Save checkpoint" }).click();

    await expect(dialog.getByRole("alert")).toContainText(
      "Couldn’t save to local storage. Nothing was saved and your text is still here — try again.",
    );
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Checkpoint" })).toHaveValue(NOTE);
    await expect(dialog.getByRole("textbox", { name: "Next step" })).toHaveValue("Ping the reviewer on Monday.");
    await expect(dialog.getByRole("button", { name: "Save checkpoint" })).toBeEnabled();

    await dialog.getByRole("button", { name: "Save checkpoint" }).click();
    await expect(dialog).toBeHidden();
    await expect(activityItems(page)).toHaveCount(4);
    await expect(resumeHeader(page)).toContainText("Ping the reviewer on Monday.");

    await page.reload();
    await expect(activityItems(page)).toHaveCount(4);
  });

  test("a failed save followed by Cancel leaves project and activity unchanged", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Field Notes App");
    await page.getByRole("button", { name: "Add checkpoint" }).click();
    const dialog = page.getByRole("dialog", { name: "Add checkpoint" });
    await dialog.getByRole("textbox", { name: "Checkpoint" }).fill("This should not be stored.");
    await dialog.getByRole("textbox", { name: "Next step" }).fill("Neither should this.");
    await failNext(page, "add_checkpoint", "storage");
    await dialog.getByRole("button", { name: "Save checkpoint" }).click();
    await expect(dialog.getByRole("alert")).not.toBeEmpty();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(dialog).toBeHidden();

    await page.reload();
    await expect(resumeHeader(page)).toContainText("Draft the onboarding copy for the first launch screen.");
    await expect(resumeHeader(page)).not.toContainText("Neither should this.");
    await expect(activityItems(page)).toHaveCount(3);
    await expect(activityItems(page).first()).not.toContainText("This should not be stored.");
    await goTo(page, "Dashboard");
    expect((await dashboardOrder(page)).slice(0, 2)).toEqual(["Trail Map Redesign", "Field Notes App"]);
  });

  test("an empty checkpoint is refused without leaving the dialog", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Portfolio Website");
    await page.getByRole("button", { name: "Add checkpoint" }).click();
    const dialog = page.getByRole("dialog", { name: "Add checkpoint" });
    await dialog.getByRole("textbox", { name: "Checkpoint" }).fill("   ");
    await dialog.getByRole("button", { name: "Save checkpoint" }).click();
    await expect(dialog.getByRole("textbox", { name: "Checkpoint" })).toBeFocused();
    await expect(dialog.getByText("Describe where you left off.")).toBeVisible();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(page.getByText("No activity yet.")).toBeVisible();
  });
});
