/**
 * FULL BROWSER keeps the last layout's decks, hidden, as rekordbox keeps its
 * players: the load keys put the selected track on them, and their own keys
 * work, unless the key is being typed into a field.
 */
import { expect, test, type Page } from "@playwright/test";

const deck = (page: Page, b = false) => page.getByRole("region", { name: b ? "Preview player B" : "Preview player", exact: true });
const titles = (page: Page) => page.locator('[role="gridcell"][data-col="title"]');

async function layout(page: Page, name: string) {
  await page.getByRole("button", { name: "Layout", exact: true }).click();
  await page.getByRole("menuitemradio", { name, exact: true }).click();
}

for (const players of ["1 PLAYER", "2 PLAYER"] as const) {
  test(`in FULL BROWSER after ${players}, the deck keys load and play the hidden decks`, async ({ page }) => {
    await page.goto("/");
    await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
    await layout(page, players);
    await layout(page, "FULL BROWSER");
    await expect(deck(page)).toBeHidden();

    const first = (await titles(page).nth(1).textContent()) ?? "";
    await titles(page).nth(1).click();
    await page.keyboard.press("Enter");
    const second = (await titles(page).nth(2).textContent()) ?? "";
    if (players === "2 PLAYER") {
      await titles(page).nth(2).click();
      await page.keyboard.press("Shift+Enter");
    }
    // Typed into a field, Space is a space; on the list, it plays deck A.
    const search = page.getByRole("searchbox").first();
    await search.click();
    await page.keyboard.press("Space");
    await expect(search).toHaveValue(" ");
    await search.fill("");
    await titles(page).nth(1).click();
    await page.keyboard.press("Space");

    await layout(page, players);
    await expect(deck(page).getByTestId("player-title")).toHaveText(first);
    await expect(page.getByRole("group", { name: "Deck A transport" }).getByRole("button", { name: "Pause", exact: true })).toBeVisible();
    if (players === "2 PLAYER") await expect(deck(page, true).getByTestId("player-title")).toHaveText(second);
  });
}
