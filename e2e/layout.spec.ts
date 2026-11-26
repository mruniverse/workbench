import { expect, test, type Page } from "@playwright/test";
import { goTo, openApp, openProject, resumeHeader } from "./support";

function filler(length: number): string {
  return "Fictitious text used only to check layout limits. ".repeat(Math.ceil(length / 50)).slice(0, length).trim();
}

async function expectHeaderFitsViewport(page: Page) {
  const viewport = page.viewportSize();
  const box = await resumeHeader(page).boundingBox();
  expect(viewport).not.toBeNull();
  expect(box).not.toBeNull();
  expect(box!.y).toBeGreaterThanOrEqual(0);
  expect(box!.y + box!.height).toBeLessThanOrEqual(viewport!.height);
}

test.describe("Resume header", () => {
  test("is fully visible at 1280×800 with the longest allowed texts, clamped with Show more", async ({ page }) => {
    await openApp(page);
    await page.getByRole("button", { name: "New project" }).click();
    const form = page.getByRole("dialog", { name: "New project" });
    const name = "Long fictitious project name for checking how the resume header wraps 0123";
    await form.getByRole("textbox", { name: "Name" }).fill(name);
    await form.getByRole("textbox", { name: "Next step" }).fill(filler(500));
    await form.getByRole("textbox", { name: "Blocker" }).fill(filler(500));
    await form.getByRole("button", { name: "Create project" }).click();
    await expect(page.getByRole("heading", { level: 2, name })).toBeFocused();

    await page.getByRole("button", { name: "Add checkpoint" }).click();
    const checkpoint = page.getByRole("dialog", { name: "Add checkpoint" });
    await checkpoint.getByRole("textbox", { name: "Checkpoint" }).fill(filler(8000));
    await checkpoint.getByRole("button", { name: "Save checkpoint" }).click();
    await expect(checkpoint).toBeHidden();

    await expectHeaderFitsViewport(page);
    const header = resumeHeader(page);
    for (const label of ["Next step", "Blocker", "Last checkpoint"]) {
      await expect(header.getByRole("button", { name: `Show more: ${label}` })).toBeInViewport();
    }
    await expect(header.getByRole("button", { name: "Add checkpoint" })).toBeInViewport();

    const more = header.getByRole("button", { name: "Show more: Last checkpoint" });
    await more.click();
    const less = header.getByRole("button", { name: "Show less: Last checkpoint" });
    await expect(less).toHaveAttribute("aria-expanded", "true");
    const region = header.getByRole("region", { name: "Last checkpoint" });
    await expect(region).toBeVisible();
    expect(await region.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
    await less.click();
    await expect(header.getByRole("button", { name: "Show more: Last checkpoint" })).toHaveAttribute("aria-expanded", "false");
    await expectHeaderFitsViewport(page);
  });

  test("short texts show no Show more toggle", async ({ page }) => {
    await openApp(page);
    await openProject(page, "Recipe Scaler CLI");
    await expectHeaderFitsViewport(page);
    await expect(resumeHeader(page).getByRole("button", { name: /^Show more/ })).toHaveCount(0);
  });

  test("the sample project with a long checkpoint offers Show more in the header", async ({ page }) => {
    await openApp(page);
    await goTo(page, "Projects");
    await page.getByRole("main").getByRole("button", { name: /Field Notes App/ }).click();
    await expectHeaderFitsViewport(page);
    const header = resumeHeader(page);
    await header.getByRole("button", { name: "Show more: Last checkpoint" }).click();
    await expect(header).toContainText("needs backoff before anyone tries it on a flaky connection.");
  });
});
