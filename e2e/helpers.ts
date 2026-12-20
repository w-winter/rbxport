import { expect, type Page } from "@playwright/test";

declare global {
  interface Window {
    /** The browser mock's stand-in for the native menu bar (`onMenu` in `src/ipc/backend-mock.ts`). */
    __menu?: (id: string) => void;
  }
}

/**
 * Tooltips default off; some assertions need the real text a hover shows.
 * Must run before the page navigates — it seeds the preference the same way
 * `grid-edit.spec.ts` does, rather than clicking through Settings each time.
 */
export async function enableTooltips(page: Page): Promise<void> {
  await page.addInitScript(() => localStorage.setItem("rbl.preferences", JSON.stringify({ view: { tooltips: true } })));
}

/** The main playlist chooser also contains other destinations as options. */
export async function expectPlaylistCaption(page: Page, caption: string | RegExp): Promise<void> {
  const chooser = page.getByTestId("browser-title").getByRole("combobox", { name: "Playlists", exact: true });
  await expect(chooser).toBeVisible();
  await expect(chooser.locator("option:checked")).toHaveText(caption);
}

/** Chooses a native menu item by its id in `src-tauri/src/menu.rs`, as the shell's click would. */
export async function chooseMenuItem(page: Page, id: string): Promise<void> {
  await page.evaluate((item) => {
    if (!window.__menu) throw new Error("the app has not subscribed to the menu yet");
    window.__menu(item);
  }, id);
}
