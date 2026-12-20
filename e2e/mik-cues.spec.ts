/**
 * Import Mixed In Key Cues, against the mock: both rows right after Reload
 * Tag, each asking for the selected tracks with its own handling of the cues
 * already there, and the summary on the status line.
 */
import { expect, test } from "@playwright/test";
import { chooseMenuItem } from "./helpers";

test("Mixed In Key cues import from the track menu, keeping or replacing the cues there", async ({ page }) => {
  await page.goto("/?writable=1");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  const titles = page.locator('[role="gridcell"][data-col="title"]');
  await titles.nth(0).click();
  await titles.nth(1).click({ modifiers: ["Shift"] });

  await titles.nth(1).click({ button: "right" });
  const menu = page.getByRole("menu", { name: "Track" });
  const rows = await menu.getByRole("menuitem").allInnerTexts();
  const reload = rows.indexOf("Reload Tag");
  expect(rows.slice(reload, reload + 3)).toEqual([
    "Reload Tag", "Import Mixed In Key Cues", "Import Mixed In Key Cues, Replacing Existing",
  ]);
  await menu.getByRole("menuitem", { name: "Import Mixed In Key Cues", exact: true }).click();
  await expect(page.getByRole("contentinfo")).toContainText("Imported 16 Mixed In Key cues into 2 tracks.");

  // The Track menu in the menu bar has the same rows.
  await chooseMenuItem(page, "replace-mik-cues");
  await expect.poll(() => page.evaluate(() => window.__mikCueImports?.map((call) => [call.tracks.length, call.mode])))
    .toEqual([[2, "keepExisting"], [2, "replaceExisting"]]);
});
