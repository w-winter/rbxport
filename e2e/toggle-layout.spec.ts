import { expect, test } from "@playwright/test";

/**
 * Toggle the layout (decks and browse screen), rekordbox's b04d: unbound in
 * the Export preset, given a key in Preferences › Keyboard › View, it goes
 * to FULL BROWSER and back to the last layout with a deck, across a restart.
 */
test("Toggle the layout goes to FULL BROWSER and back to the last layout with a deck", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  const decks = page.getByRole("region", { name: /^Preview player/ });
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitemradio", { name: "2 PLAYER" }).click();
  await expect(decks).toHaveCount(2);

  await page.getByRole("banner").getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Preferences" });
  await dialog.getByRole("tab", { name: "Keyboard" }).click();
  await dialog.getByRole("button", { name: "View", exact: true }).click();
  const key = dialog.getByRole("button", { name: "Toggle the layout (decks and browse screen) key" });
  await expect(key).toHaveText("+");
  await key.click();
  await page.keyboard.press("t");
  await expect(key).toHaveText("T");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);

  await page.keyboard.press("t");
  await expect(decks).toHaveCount(0);
  await page.keyboard.press("t");
  await expect(decks).toHaveCount(2);

  await page.keyboard.press("t");
  await expect(decks).toHaveCount(0);
  await page.reload();
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await expect(decks).toHaveCount(0);
  await page.keyboard.press("t");
  await expect(decks).toHaveCount(2);
});
