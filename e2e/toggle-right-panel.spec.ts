import { expect, test, type Page } from "@playwright/test";

/**
 * Show/Hide My Tag/Information: an app-owned key, unbound until given one in
 * Preferences › Keyboard › View. It closes the My Tag or information window
 * on the right, and opens again the one last shown, across a restart.
 */
async function bindKey(page: Page, key: string) {
  await page.getByRole("banner").getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Preferences" });
  await dialog.getByRole("tab", { name: "Keyboard" }).click();
  await dialog.getByRole("button", { name: "View", exact: true }).click();
  const field = dialog.getByRole("button", { name: "Show/Hide My Tag/Information key" });
  await expect(field).toHaveText("+");
  await field.click();
  await page.keyboard.press(key);
  await expect(field).toHaveText(key.toUpperCase());
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
}

test("Show/Hide My Tag/Information closes the right-hand window and opens the last one again", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  const rail = page.getByRole("toolbar", { name: "Browser panels" });
  const myTag = rail.getByRole("button", { name: "My Tag" });
  const info = rail.getByRole("button", { name: "Information" });
  await bindKey(page, "t");

  // Nothing has been shown yet: the information window, as Command+I opens.
  await page.keyboard.press("t");
  await expect(info).toHaveAttribute("aria-pressed", "true");

  await myTag.click();
  await expect(myTag).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("t");
  await expect(myTag).toHaveAttribute("aria-pressed", "false");
  await expect(info).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("t");
  await expect(myTag).toHaveAttribute("aria-pressed", "true");
  await expect(info).toHaveAttribute("aria-pressed", "false");

  await page.keyboard.press("t");
  await expect(myTag).toHaveAttribute("aria-pressed", "false");
  await page.reload();
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await expect(myTag).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("t");
  await expect(myTag).toHaveAttribute("aria-pressed", "true");
});
