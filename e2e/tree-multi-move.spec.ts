/**
 * Several playlists picked in the tree with ⌘ or Shift and dragged together:
 * they land as one run where they were dropped, in tree order, as one Undo.
 */
import { expect, test, type Locator, type Page } from "@playwright/test";
import { chooseMenuItem } from "./helpers";

const node = (page: Page, name: string): Locator =>
  page.getByRole("treeitem").filter({ has: page.getByText(name, { exact: true }) });

/** The USB folder's playlists, in tree order. */
const usb = async (page: Page) => {
  const rows = await page.getByRole("treeitem").evaluateAll((els) =>
    els.map((el) => ({ depth: getComputedStyle(el).paddingLeft, name: el.textContent.trim() })));
  const start = rows.findIndex((row) => row.name === "USB");
  const end = rows.findIndex((row, at) => at > start && row.depth === rows[start]?.depth);
  return rows.slice(start + 1, end).map((row) => row.name);
};

const selected = async (page: Page) =>
  page.locator('[role="treeitem"][aria-selected="true"]').evaluateAll((els) => els.map((el) => el.textContent.trim()));

async function open(page: Page) {
  await page.goto("/?writable=1");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
}

test("⌘-clicked playlists move together to where one of them is dropped, as one Undo", async ({ page }) => {
  await open(page);
  const before = await usb(page);
  expect(before.slice(0, 5)).toEqual(["Eurodance", "Latin", "Main", "Main: Vocal", "Melodic Techno"]);

  await node(page, "Eurodance").click();
  await node(page, "Main").click({ modifiers: ["ControlOrMeta"] });
  expect(await selected(page)).toEqual(["Eurodance", "Main"]);
  // The track list shows the playlist clicked last.
  await expect(page.getByTestId("browser-title")).toContainText("Main (");

  const target = node(page, "Melodic Techno");
  const box = await target.boundingBox();
  if (!box) throw new Error("the target row is not on screen");
  await node(page, "Eurodance").dragTo(target, { targetPosition: { x: 40, y: box.height - 2 } });

  await expect(page.getByRole("contentinfo")).toContainText("Moved 2 items.");
  const moved = ["Latin", "Main: Vocal", "Melodic Techno", "Eurodance", "Main", ...before.slice(5)];
  await expect.poll(() => usb(page)).toEqual(moved);

  await chooseMenuItem(page, "undo");
  await expect(page.getByRole("contentinfo")).toContainText("Edit undone.");
  await expect.poll(() => usb(page)).toEqual(before);
});

test("Shift-click picks the run between, and a plain click picks one again", async ({ page }) => {
  await open(page);
  await node(page, "Latin").click();
  await node(page, "Melodic Techno").click({ modifiers: ["Shift"] });
  expect(await selected(page)).toEqual(["Latin", "Main", "Main: Vocal", "Melodic Techno"]);
  // ⌘-clicking one off leaves the rest.
  await node(page, "Main").click({ modifiers: ["ControlOrMeta"] });
  expect(await selected(page)).toEqual(["Latin", "Main: Vocal", "Melodic Techno"]);

  await node(page, "Main: Vocal").click();
  expect(await selected(page)).toEqual(["Main: Vocal"]);
  await expect(page.getByTestId("browser-title")).toContainText("Main: Vocal (");
});
