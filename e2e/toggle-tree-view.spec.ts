import { expect, test, type Page } from "@playwright/test";

/**
 * Show/Hide Tree View: an app-owned key, unbound until given one in
 * Preferences › Keyboard › View. It hides the tree and its rail so the track
 * list takes their width, and shows them again on the tab last used, across a
 * restart.
 */
async function bindKey(page: Page, key: string) {
  await page.getByRole("banner").getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Preferences" });
  await dialog.getByRole("tab", { name: "Keyboard" }).click();
  await dialog.getByRole("button", { name: "View", exact: true }).click();
  const field = dialog.getByRole("button", { name: "Show/Hide Tree View key" });
  await expect(field).toHaveText("+");
  await field.click();
  await page.keyboard.press(key);
  await expect(field).toHaveText(key.toUpperCase());
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
}

test("Show/Hide Tree View hides the tree for the track list, and brings it back on the last tab", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  const tree = page.getByRole("navigation", { name: "Library" });
  const histories = page.getByRole("tab", { name: "Histories" });
  const listLeft = async () => (await page.getByTestId("browser-title").boundingBox())?.x ?? NaN;
  await histories.click();
  await expect(histories).toHaveAttribute("aria-selected", "true");
  const shownAt = await listLeft();
  await bindKey(page, "t");

  await page.keyboard.press("t");
  await expect(tree).toBeHidden();
  expect(await listLeft()).toBeLessThan(shownAt - 100);
  await page.keyboard.press("t");
  await expect(tree).toBeVisible();
  await expect(histories).toHaveAttribute("aria-selected", "true");
  expect(await listLeft()).toBe(shownAt);

  await page.keyboard.press("t");
  await expect(tree).toBeHidden();
  await page.reload();
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await expect(tree).toBeHidden();
  await page.keyboard.press("t");
  await expect(tree).toBeVisible();
  await expect(histories).toHaveAttribute("aria-selected", "true");
});
