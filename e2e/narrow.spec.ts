import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, goTo, main, openApp, projectList } from "./support";

/** Neither the document nor any of the app's scroll containers is wider than its box. */
async function expectNoHorizontalScroll(page: Page) {
  const overflowing = await page.evaluate(() =>
    [document.documentElement, ...document.querySelectorAll<HTMLElement>(".main, .page, .list-scroll, .detail-pane, .modal")]
      .filter((element) => element.scrollWidth > element.clientWidth + 1)
      .map((element) => element.className || element.tagName),
  );
  expect(overflowing).toEqual([]);
}

test.describe("Narrow layout (390×844)", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("list and detail are steps, and going back restores focus to the project", async ({ page }) => {
    await openApp(page);
    await goTo(page, "Projects");
    const row = projectList(page).getByRole("button", { name: /Recipe Scaler CLI/ });
    await row.click();

    await expect(page.getByRole("heading", { level: 2, name: "Recipe Scaler CLI" })).toBeFocused();
    await expect(projectList(page)).toBeHidden();
    await expect(main(page)).toContainText("Add unit conversion between cups, grams and millilitres.");
    await expectNoHorizontalScroll(page);

    await page.getByRole("button", { name: "All projects" }).click();
    await expect(row).toBeFocused();
    await expect(row).toHaveAttribute("aria-current", "true");
    await expect(page.getByRole("heading", { level: 2, name: "Recipe Scaler CLI" })).toBeHidden();
  });

  test("reopening restores the selected project as the detail step", async ({ page }) => {
    await openApp(page);
    await main(page).getByRole("button", { name: "Field Notes App" }).click();
    await page.getByRole("tab", { name: "Knowledge" }).click();
    await page.reload();
    await expect(page.getByRole("heading", { level: 2, name: "Field Notes App" })).toBeVisible();
    await expect(page.getByRole("tab", { name: "Knowledge" })).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("button", { name: "All projects" })).toBeVisible();
  });

  test("dashboard, list, detail and dialog pass axe without horizontal scroll", async ({ page }) => {
    await openApp(page);
    await expectNoHorizontalScroll(page);
    await expectNoAxeViolations(page);
    await goTo(page, "Projects");
    await expectNoAxeViolations(page);
    await projectList(page).getByRole("button", { name: /Field Notes App/ }).click();
    await expectNoHorizontalScroll(page);
    await expectNoAxeViolations(page);
    await page.getByRole("button", { name: "Add checkpoint" }).click();
    await expect(page.getByRole("dialog", { name: "Add checkpoint" })).toBeVisible();
    await expectNoHorizontalScroll(page);
    await expectNoAxeViolations(page);
  });
});

test.describe("Reflow at 320 CSS px", () => {
  test.use({ viewport: { width: 320, height: 640 } });

  test("dashboard and project detail do not scroll horizontally", async ({ page }) => {
    await openApp(page);
    await expectNoHorizontalScroll(page);
    await main(page).getByRole("button", { name: "Trail Map Redesign" }).click();
    await expect(page.getByRole("heading", { level: 2, name: "Trail Map Redesign" })).toBeVisible();
    await expectNoHorizontalScroll(page);
  });
});
