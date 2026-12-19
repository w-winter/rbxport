import { expect, test, type Locator, type Page } from "@playwright/test";

/**
 * Sort Items (#443): a folder's, or the Playlists heading's, children put in
 * name order from the tree's menu, as rekordbox 7.2.19 does
 * (`TreeViewer::treeMessageSortItem` @0x10156621c), Z to A, or by date
 * modified or created either way; the row is left out of an empty folder's menu
 * (`showTreeViewPopupMenu` @0x10011b3cc). The mock made its fixture's
 * playlists in tree order.
 */

async function open(page: Page) {
  await page.goto("/?writable=1");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
}

function item(page: Page, name: string): Locator {
  return page.getByRole("treeitem").filter({ hasText: name }).first();
}

/** The names of the rows between two top-level folders, in tree order. */
async function between(page: Page, first: string, next: string): Promise<string[]> {
  const labels = await page.getByRole("treeitem").evaluateAll((rows) =>
    rows.map((row) => row.querySelector("span[class*='label']")?.textContent ?? ""));
  return labels.slice(labels.indexOf(first) + 1, labels.indexOf(next));
}

async function menuOf(page: Page, node: Locator, name: string): Promise<Locator> {
  await node.click({ button: "right" });
  const menu = page.getByRole("menu", { name });
  await expect(menu).toBeVisible();
  return menu;
}

async function sortBy(page: Page, folder: string, order: string) {
  await menuOf(page, item(page, folder), "Folder");
  await page.getByRole("menuitem", { name: "Sort Items", exact: true }).hover();
  await page.getByRole("menuitem", { name: order, exact: true }).click();
  await expect(page.getByRole("contentinfo")).toContainText(`Sorted ${folder}.`);
}

test("Sort Items puts a folder's playlists in name order", async ({ page }) => {
  await open(page);
  expect(await between(page, "CURRENT", "USB")).toEqual(["Melodic Vox", "Hardstyle", "Drum and Bass", "Fresh 128s"]);

  await sortBy(page, "CURRENT", "Name (A to Z)");
  await expect.poll(() => between(page, "CURRENT", "USB")).toEqual(["Drum and Bass", "Fresh 128s", "Hardstyle", "Melodic Vox"]);
});

test("Sort Items by name Z to A reverses the name order", async ({ page }) => {
  await open(page);
  await sortBy(page, "CURRENT", "Name (Z to A)");
  await expect.poll(() => between(page, "CURRENT", "USB")).toEqual(["Melodic Vox", "Hardstyle", "Fresh 128s", "Drum and Bass"]);
});

test("Sort Items by date created puts the newest playlist first", async ({ page }) => {
  await open(page);
  await sortBy(page, "CURRENT", "Date Created (Newest First)");
  await expect.poll(() => between(page, "CURRENT", "USB")).toEqual(["Fresh 128s", "Drum and Bass", "Hardstyle", "Melodic Vox"]);
});

test("Sort Items by date modified puts the playlist last given a track first, or last", async ({ page }) => {
  await open(page);
  const rows = page.getByRole("row").filter({ has: page.getByRole("gridcell") });
  await rows.nth(1).dragTo(item(page, "Hardstyle"));
  await expect(page.getByRole("contentinfo")).toContainText("to Hardstyle.");

  // The others have not changed since they were made, so they stand newest
  // made first: neither name order nor the order they had.
  await sortBy(page, "CURRENT", "Date Modified (Newest First)");
  await expect.poll(() => between(page, "CURRENT", "USB")).toEqual(["Hardstyle", "Fresh 128s", "Drum and Bass", "Melodic Vox"]);
  await sortBy(page, "CURRENT", "Date Modified (Oldest First)");
  await expect.poll(() => between(page, "CURRENT", "USB")).toEqual(["Melodic Vox", "Drum and Bass", "Fresh 128s", "Hardstyle"]);
});

test("the Playlists heading offers Sort Items, and an empty folder does not", async ({ page }) => {
  await open(page);
  const heading = page.locator('[role="treeitem"][data-kind="collection"]');
  let menu = await menuOf(page, heading, "Playlists");
  await expect(menu.getByRole("menuitem", { name: "Sort Items", exact: true })).toBeEnabled();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();

  menu = await menuOf(page, item(page, "CURRENT"), "Folder");
  await menu.getByRole("menuitem", { name: "Create New Folder", exact: true }).click();
  await expect(page.getByRole("contentinfo")).toContainText("Created New folder.");
  await page.getByRole("textbox", { name: "Rename New folder" }).press("Enter");
  menu = await menuOf(page, item(page, "New folder"), "Folder");
  await expect(menu.getByRole("menuitem", { name: "Delete Folder", exact: true })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: "Sort Items", exact: true })).toHaveCount(0);
});

test("Sort Items from a key refuses over a searched tree, as the menu's does", async ({ page }) => {
  // Bind the unbound command (0x500d) to a key, as the Keyboard pane would.
  await page.addInitScript(() => localStorage.setItem("rbl.preferences", JSON.stringify({
    keyboard: { preset: "export", overrides: { sortItems: { key: "y", shiftKey: true, altKey: true } } },
  })));
  await open(page);
  const order = ["Melodic Vox", "Hardstyle", "Drum and Bass", "Fresh 128s"];
  expect(await between(page, "CURRENT", "USB")).toEqual(order);

  const search = page.getByRole("searchbox", { name: "Search library tree" });
  await search.fill("CURRENT");
  await item(page, "CURRENT").click();
  await page.keyboard.press("Shift+Alt+KeyY");
  await expect(page.getByRole("contentinfo")).toContainText("Playlist cannot be edited or deleted while searching.");

  // CURRENT stays selected; a second click on it would start a rename.
  await search.fill("");
  await search.blur();
  expect(await between(page, "CURRENT", "USB")).toEqual(order);
  await page.keyboard.press("Shift+Alt+KeyY");
  await expect(page.getByRole("contentinfo")).toContainText("Sorted CURRENT.");
  await expect.poll(() => between(page, "CURRENT", "USB")).toEqual(["Drum and Bass", "Fresh 128s", "Hardstyle", "Melodic Vox"]);
});

for (const { name, writable, protectLibrary, message } of [
  { name: "Library Protection", writable: true, protectLibrary: true, message: "Editing is locked by Library Protection. Turn it off in Preferences to edit." },
  { name: "a read-only library", writable: false, protectLibrary: false, message: "Editing is locked while rekordbox is running. Quit rekordbox to enable editing." },
]) {
  test(`Sort Items from a key refuses with ${name}`, async ({ page }) => {
    await page.addInitScript((protect) => localStorage.setItem("rbl.preferences", JSON.stringify({
      advanced: { protectLibrary: protect },
      keyboard: { preset: "export", overrides: { sortItems: { key: "y", shiftKey: true, altKey: true } } },
    })), protectLibrary);
    await page.goto(writable ? "/?writable=1" : "/");
    await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
    const order = ["Melodic Vox", "Hardstyle", "Drum and Bass", "Fresh 128s"];
    expect(await between(page, "CURRENT", "USB")).toEqual(order);
    await item(page, "CURRENT").click();
    await page.keyboard.press("Shift+Alt+KeyY");
    const alert = page.getByRole("contentinfo").getByRole("alert");
    await expect(alert).toContainText(message);
    const preferencesButton = alert.getByRole("button", { name: "Open Preferences" });
    if (protectLibrary) {
      await expect(preferencesButton).toBeVisible();
    } else {
      await expect(preferencesButton).toHaveCount(0);
    }
    expect(await between(page, "CURRENT", "USB")).toEqual(order);
  });
}
