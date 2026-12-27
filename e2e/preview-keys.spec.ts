/**
 * Preview : Play/Stop and Preview : Skip, the Browse keys rekordbox's Export
 * preset binds to Command+P and Command+[ (`7001`, `7002`): see
 * `docs/reference/shortcut-commands.md`.
 */
import { expect, test, type Page } from "@playwright/test";

/** The mock's fourth row is analysed, so its waveform draws the preview's playhead. */
const ROW = 3;
const SKIP_SECONDS = 30;

async function selectRow(page: Page) {
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await page.locator('[role="gridcell"][data-col="title"]').nth(ROW).click();
  const cell = page.locator('[role="gridcell"][data-col="preview"]').nth(ROW);
  const wave = cell.locator("canvas").first();
  const box = await wave.boundingBox();
  if (!box) throw new Error("the waveform has no box");
  const [minutes, seconds] = (await page.locator('[role="gridcell"][data-col="duration"]').nth(ROW).innerText())
    .split(":").map(Number);
  const head = cell.locator('[class*="previewHead"]');
  /** Where the playhead is, as a fraction of the track. */
  const at = async () => await head.evaluate((el) => new DOMMatrixReadOnly(getComputedStyle(el).transform).m41) / box.width;
  return { stop: cell.getByRole("button", { name: "Stop" }), at, durationSec: (minutes ?? 0) * 60 + (seconds ?? 0) };
}

test("Preview : Play/Stop previews the selected track from its start, and stops it", async ({ page }) => {
  const { stop, at } = await selectRow(page);
  await page.keyboard.press("ControlOrMeta+p");
  await expect(stop).toBeVisible();
  expect(await at()).toBeLessThan(0.05);
  await page.keyboard.press("ControlOrMeta+p");
  await expect(stop).toHaveCount(0);
});

test("Preview : Skip moves the selected track's preview on 30 seconds, and stops it at the end", async ({ page }) => {
  const { stop, at, durationSec } = await selectRow(page);
  expect(durationSec).toBeGreaterThan(SKIP_SECONDS);
  await page.keyboard.press("ControlOrMeta+p");
  await expect(stop).toBeVisible();
  const before = await at();
  await page.keyboard.press("ControlOrMeta+BracketLeft");
  await expect.poll(at).toBeGreaterThan(before + (SKIP_SECONDS - 2) / durationSec);
  expect(await at()).toBeLessThan(before + (SKIP_SECONDS + 5) / durationSec);

  for (let skips = 0; skips < Math.ceil(durationSec / SKIP_SECONDS); skips++) {
    await page.keyboard.press("ControlOrMeta+BracketLeft");
  }
  await expect(stop).toHaveCount(0);
});
