import { expect, test } from "@playwright/test";
import { activityItems, dashboardOrder, failNext, goTo, main, openApp, openProject, projectList } from "./support";

test.describe("Projects", () => {
  test("creating a project selects it, and the next opening restores the selection and tab", async ({ page }) => {
    await openApp(page);
    await page.getByRole("button", { name: "New project" }).click();
    const dialog = page.getByRole("dialog", { name: "New project" });
    await dialog.getByRole("textbox", { name: "Name" }).fill("  Bike Repair Log  ");
    await dialog.getByRole("radio", { name: "Paused" }).check();
    await dialog.getByRole("textbox", { name: "Next step" }).fill("Order a new chain tool.");
    await dialog.getByRole("textbox", { name: "Blocker" }).fill("Waiting for the shop to reopen.");
    await dialog.getByRole("button", { name: "Create project" }).click();

    const heading = page.getByRole("heading", { level: 2, name: "Bike Repair Log" });
    await expect(heading).toBeFocused();
    await expect(page.getByText("Project created.")).toBeVisible();
    await page.getByRole("tab", { name: "Knowledge" }).click();
    await expect(page.getByRole("tabpanel", { name: "Knowledge" }).getByRole("button", { name: "Choose folder" })).toBeVisible();

    await page.reload();
    await expect(page.getByRole("heading", { level: 1, name: "Projects" })).toBeVisible();
    await expect(heading).toBeVisible();
    await expect(page.getByRole("tab", { name: "Knowledge" })).toHaveAttribute("aria-selected", "true");
    await expect(projectList(page).getByRole("button", { name: /Bike Repair Log/ })).toHaveAttribute("aria-current", "true");

    await goTo(page, "Dashboard");
    // Blocked and paused, so it joins the blocked group as the most recently updated one.
    expect((await dashboardOrder(page)).slice(0, 3)).toEqual(["Trail Map Redesign", "Field Notes App", "Bike Repair Log"]);
  });

  test("the Activity tab is restored too, and switching projects keeps the chosen tab", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Field Notes App");
    await expect(page.getByRole("tab", { name: "Activity" })).toHaveAttribute("aria-selected", "true");
    await expect(activityItems(page)).toHaveCount(3);
    await page.getByRole("tab", { name: "Knowledge" }).click();
    await projectList(page).getByRole("button", { name: /Recipe Scaler CLI/ }).click();
    await expect(page.getByRole("tab", { name: "Knowledge" })).toHaveAttribute("aria-selected", "true");
    await page.getByRole("tab", { name: "Activity" }).click();

    await page.reload();
    await expect(page.getByRole("heading", { level: 2, name: "Recipe Scaler CLI" })).toBeVisible();
    await expect(page.getByRole("tab", { name: "Activity" })).toHaveAttribute("aria-selected", "true");
  });

  test("archiving hides a project from the Dashboard; the Archived filter restores it", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Portfolio Website");
    await page.getByRole("button", { name: "Archive", exact: true }).click();
    await expect(page.getByText("Project archived. It’s hidden from the Dashboard.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Portfolio Website" })).toBeFocused();
    await expect(page.getByRole("button", { name: "Archived", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(projectList(page).getByRole("button", { name: /Portfolio Website/ })).toHaveAttribute("aria-current", "true");

    // A selection that is archived reopens on the Dashboard.
    await page.reload();
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    expect(await dashboardOrder(page)).not.toContain("Portfolio Website");

    await goTo(page, "Projects");
    await page.getByRole("button", { name: "Archived", exact: true }).click();
    await expect(projectList(page).getByRole("button")).toHaveCount(2);
    await projectList(page).getByRole("button", { name: /Portfolio Website/ }).click();
    await page.getByRole("button", { name: "Restore" }).click();
    await expect(page.getByText("Project restored.")).toBeVisible();
    await expect(page.getByRole("button", { name: /^Current/ })).toHaveAttribute("aria-pressed", "true");

    await goTo(page, "Dashboard");
    expect(await dashboardOrder(page)).toContain("Portfolio Website");
  });

  test("a saved selection that no longer exists reopens on the Dashboard", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Recipe Scaler CLI");
    await page.evaluate(() => {
      const key = "workbench.fixtures.v1";
      const state = JSON.parse(localStorage.getItem(key) ?? "{}");
      state.uiState.selectedProjectId = "p-missing";
      localStorage.setItem(key, JSON.stringify(state));
    });
    await page.reload();
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    await goTo(page, "Projects");
    await expect(main(page).getByText("Select a project to see where you left off.")).toBeVisible();
  });

  test("cancelling an edit changes nothing, with the button or with Escape", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Recipe Scaler CLI");
    const edit = page.getByRole("button", { name: "Edit" });

    await edit.click();
    let dialog = page.getByRole("dialog", { name: "Edit project" });
    await dialog.getByRole("textbox", { name: "Name" }).fill("Renamed by mistake");
    await dialog.getByRole("radio", { name: "Done" }).check();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(dialog).toBeHidden();
    await expect(edit).toBeFocused();

    await edit.click();
    dialog = page.getByRole("dialog", { name: "Edit project" });
    await expect(dialog.getByRole("textbox", { name: "Name" })).toHaveValue("Recipe Scaler CLI");
    await dialog.getByRole("textbox", { name: "Next step" }).fill("Something else");
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(edit).toBeFocused();

    await page.reload();
    await expect(page.getByRole("heading", { level: 2, name: "Recipe Scaler CLI" })).toBeVisible();
    await expect(page.locator("section.resume")).toContainText("Add unit conversion between cups, grams and millilitres.");
    await expect(activityItems(page)).toHaveCount(1);
    await goTo(page, "Dashboard");
    expect(await dashboardOrder(page)).toEqual([
      "Trail Map Redesign",
      "Field Notes App",
      "Garden Sensor Logger",
      "Recipe Scaler CLI",
      "Portfolio Website",
    ]);
  });

  test("invalid fields are explained and focused before anything is saved", async ({ page }) => {
    await openApp(page);
    await page.getByRole("button", { name: "New project" }).click();
    const dialog = page.getByRole("dialog", { name: "New project" });
    await dialog.getByRole("textbox", { name: "Next step" }).fill("x".repeat(501));
    await dialog.getByRole("button", { name: "Create project" }).click();

    const name = dialog.getByRole("textbox", { name: "Name" });
    await expect(name).toBeFocused();
    await expect(name).toHaveAttribute("aria-invalid", "true");
    await expect(name).toHaveAccessibleDescription("Enter a project name.");
    await expect(dialog.getByRole("textbox", { name: "Next step" })).toHaveAccessibleDescription(
      /Next step must be 500 characters or fewer\./,
    );
    await expect(dialog.getByText("501 / 500")).toBeVisible();

    await name.fill("x".repeat(81));
    await expect(name).toHaveAccessibleDescription("Name must be 80 characters or fewer.");
    await dialog.getByRole("button", { name: "Cancel" }).click();
    expect(await dashboardOrder(page)).toHaveLength(5);
  });

  test("an edit that fails keeps the dialog open with the draft", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Portfolio Website");
    await page.getByRole("button", { name: "Edit" }).click();
    const dialog = page.getByRole("dialog", { name: "Edit project" });
    await dialog.getByRole("textbox", { name: "Blocker" }).fill("Need final copy from the client.");
    await failNext(page, "update_project", "storage");
    await dialog.getByRole("button", { name: "Save changes" }).click();

    await expect(dialog.getByRole("alert")).toContainText("Couldn’t save to local storage. Nothing was saved");
    await expect(dialog.getByRole("textbox", { name: "Blocker" })).toHaveValue("Need final copy from the client.");
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.locator("section.resume").getByText("Blocked", { exact: true })).toBeVisible();
  });
});
