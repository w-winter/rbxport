/**
 * The tree's rekordbox xml section, against the mock: a file chosen from the
 * heading's menu, a playlist of it looked through in the browser, and that
 * playlist imported into the library.
 */
import { expect, test } from "@playwright/test";

test("rekordbox xml shows a chosen file's playlists, opens their tracks and imports one", async ({ page }) => {
  await page.goto("/?writable=1");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  const tree = page.getByRole("navigation", { name: "Library" }).first();
  const row = (text: string) => tree.getByRole("treeitem").getByText(text, { exact: true });
  await tree.getByRole("tab", { name: "rekordbox xml" }).click();
  const heading = row("rekordbox xml");
  await expect(row("No file chosen")).toBeVisible();

  await heading.click({ button: "right" });
  await page.getByRole("menu", { name: "rekordbox xml" }).getByRole("menuitem", { name: "Choose rekordbox xml…" }).click();
  const peak = row("Peak");
  await expect(peak).toBeVisible();
  await expect(row("Sets")).toBeVisible();
  await expect(row("No file chosen")).toHaveCount(0);

  // Its All Tracks lists every track of the file, and a playlist its own.
  await row("All Tracks").click();
  await expect(page.locator('[role="gridcell"][data-col="title"]')).toHaveCount(7);
  await peak.click();
  await expect(page.locator('[role="gridcell"][data-col="title"]')).toHaveText(["Big Room", "Breakdown", "Closer"]);

  // Import Playlist brings it into the library by its place in the file.
  await peak.click({ button: "right" });
  await page.getByRole("menu", { name: "Playlist" }).getByRole("menuitem", { name: "Import Playlist", exact: true }).click();
  await expect(page.getByRole("contentinfo")).toContainText("2 tracks imported");
  expect(await page.evaluate(() => window.__xmlImported)).toEqual(["xml:2"]);
});

test("Import To Collection over the file's tracks imports them through the file and asks about tracks already here", async ({ page }) => {
  await page.goto("/?writable=1");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  const tree = page.getByRole("navigation", { name: "Library" }).first();
  const row = (text: string) => tree.getByRole("treeitem").getByText(text, { exact: true });
  await tree.getByRole("tab", { name: "rekordbox xml" }).click();
  await row("rekordbox xml").click({ button: "right" });
  await page.getByRole("menu", { name: "rekordbox xml" }).getByRole("menuitem", { name: "Choose rekordbox xml…" }).click();
  await row("Peak").click();
  await page.evaluate(() => { window.__xmlExisting = 2; });

  const titles = page.locator('[role="gridcell"][data-col="title"]');
  await titles.first().click();
  await titles.nth(1).click({ modifiers: ["Shift"] });
  await titles.first().click({ button: "right" });
  await page.getByRole("menu", { name: "Track" }).getByRole("menuitem", { name: "Import To Collection", exact: true }).click();

  await expect(page.getByRole("contentinfo")).toContainText("tags loaded on 2");
  expect(await page.evaluate(() => window.__xmlTracksImported?.length)).toBe(2);
  expect(await page.evaluate(() => window.__xmlLoadTags)).toBe(true);
  const asked = await page.evaluate(() => window.__confirmed ?? []);
  expect(asked.at(-1)).toContain("2 tracks already exist in the current collection.");
  expect(asked.at(-1)).toContain("Do you want to load information in the tag of the library being imported?");
});
