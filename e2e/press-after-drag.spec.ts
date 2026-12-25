/**
 * The first press after a track is dragged onto a deck reaches the control it
 * lands on. WebKit sends no `pointerdown` for the first press after a drag and
 * drop (WebKit bug 202287); see `src/lib/pointerDownAfterDrag.ts`.
 */
import { expect, test, type Locator, type Page } from "@playwright/test";

/** 2 PLAYER, with the first track dragged onto deck A. */
async function dragTrackOntoDeckA(page: Page): Promise<Locator> {
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitemradio", { name: "2 PLAYER" }).click();
  const deck = page.getByRole("region", { name: "Preview player", exact: true });
  const title = page.locator('[role="gridcell"][data-col="title"]').first();
  const loaded = await title.innerText();
  await title.dragTo(deck);
  await expect(deck.getByTestId("player-title")).toHaveText(loaded);
  return deck;
}

/** One press, dragged upward by `pixels`, then let go. */
async function dragUp(page: Page, control: Locator, pixels: number) {
  const box = await control.boundingBox();
  if (!box) throw new Error("control not on screen");
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x, y - pixels, { steps: 6 });
  await page.mouse.up();
}

test("an EQ knob turns from the first press after a track is dragged onto a deck", async ({ page }) => {
  await dragTrackOntoDeckA(page);
  const knob = page.getByRole("slider", { name: "Deck A high EQ" });
  await expect(knob).toHaveAttribute("aria-valuetext", "Flat");
  await dragUp(page, knob, 30);
  await expect(knob).not.toHaveAttribute("aria-valuetext", "Flat");
});

test("the BPM circle moves the tempo from the first press after a track is dragged onto a deck", async ({ page }) => {
  const deck = await dragTrackOntoDeckA(page);
  const circle = deck.getByRole("group", { name: "Tempo", exact: true });
  const percent = circle.getByTestId("player-tempo-percent");
  await expect(percent).toHaveText("0.00%");
  await dragUp(page, circle, 30);
  await expect(percent).not.toHaveText("0.00%");
});
