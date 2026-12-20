/**
 * The 2 PLAYER layout, after rekordbox's two-deck horizontal arrangement: both
 * detail waveforms across the top, deck A's over deck B's, with one zoom
 * cluster at their left; under them deck A, the mixer and deck B side by
 * side, a CDJ, a mixer and a CDJ. Each deck is a title row, its overview and
 * phrase bar, and a control area that reads Q, MT, CUE and PLAY down one
 * column, then the BPM circle or the tempo slider in its place, with the loop
 * controls and the pad panel on the deck's outer side.
 */
import { expect, test, type Locator, type Page } from "@playwright/test";

async function token(page: Page, name: string): Promise<number> {
  const value = await page.evaluate(
    (n) => getComputedStyle(document.documentElement).getPropertyValue(n),
    name,
  );
  return Number.parseFloat(value);
}

type Box = { x: number; y: number; width: number; height: number };
const box = async (locator: Locator): Promise<Box> =>
  (await locator.boundingBox()) ?? { x: 0, y: 0, width: 0, height: 0 };
const bottom = (b: Box) => b.y + b.height;
const right = (b: Box) => b.x + b.width;

/** Both decks loaded: the selected rows on A and B via the track menu. */
async function twoPlayer(page: Page, query = "", rows: readonly [number, number] = [0, 1]) {
  await page.goto(`/${query}`);
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitemradio", { name: "2 PLAYER" }).click();
  await page.locator('[role="gridcell"][data-col="title"]').nth(rows[0]).dblclick();
  const cell = page.locator('[role="gridcell"][data-col="title"]').nth(rows[1]);
  await cell.click({ button: "right" });
  const menu = page.getByRole("menu", { name: "Track" });
  await menu.getByRole("menuitem", { name: "Load", exact: true }).hover();
  await menu.getByRole("menuitem", { name: "Load track to player 2" }).click();
  const a = page.getByRole("region", { name: "Preview player", exact: true });
  const b = page.getByRole("region", { name: "Preview player B" });
  await expect(b.getByTestId("player-title")).not.toHaveText("");
  return { a, b };
}

/** A deck's lane in the waveform band, where its detail is drawn. */
const lane = (page: Page, deck: "A" | "B") => page.getByRole("region", { name: `Deck ${deck} waveform` });

/** Painted rows in canvas coordinates. */
async function paintedRows(canvas: Locator): Promise<{ first: number; last: number; height: number; cssHeight: number }> {
  return canvas.evaluate((element: HTMLCanvasElement) => {
    const context = element.getContext("2d");
    const { width, height } = element;
    if (!context || !width || !height) return { first: -1, last: -1, height, cssHeight: element.getBoundingClientRect().height };
    const pixels = context.getImageData(0, 0, width, height).data;
    let first = -1;
    let last = -1;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        if ((pixels[(y * width + x) * 4 + 3] ?? 0) === 0) continue;
        if (first === -1) first = y;
        last = y;
        break;
      }
    }
    return { first, last, height, cssHeight: element.getBoundingClientRect().height };
  });
}

test("both loaded waveforms are drawn the right way up in their lanes, clear of the beat-marker heads", async ({ page }) => {
  await twoPlayer(page, "", [3, 4]);
  const markerTop = await token(page, "--s-beat-marker-top");
  const markerBottom = await token(page, "--s-beat-marker-bottom");
  for (const deck of ["A", "B"] as const) {
    const detail = lane(page, deck).getByTestId("player-detail");
    await expect(detail).not.toHaveAttribute("data-pcm", /.+/);
    const canvas = detail.locator("canvas").first();
    await expect.poll(async () => (await paintedRows(canvas)).first).toBeGreaterThanOrEqual(0);
    const rows = await paintedRows(canvas);
    const scale = rows.height / rows.cssHeight;
    expect(rows.first / scale).toBeGreaterThanOrEqual(markerTop - 1);
    expect((rows.height - 1 - rows.last) / scale).toBeGreaterThanOrEqual(markerBottom - 1);
    expect(await canvas.evaluate((el) => getComputedStyle(el).transform)).toBe("none");
  }
});

test("close-zoom PCM respects the waveform band on both decks", async ({ page }) => {
  await page.addInitScript(() => {
    const session = JSON.parse(localStorage.getItem("rbl.session") ?? "{}") as { waveformZoom?: { a: number; b: number } };
    session.waveformZoom = { a: 0.5, b: 0.5 };
    localStorage.setItem("rbl.session", JSON.stringify(session));
  });
  await twoPlayer(page, "", [3, 4]);
  const markerTop = await token(page, "--s-beat-marker-top");
  const markerBottom = await token(page, "--s-beat-marker-bottom");
  for (const deck of ["A", "B"] as const) {
    const detail = lane(page, deck).getByTestId("player-detail");
    await expect(detail).toHaveAttribute("data-pcm");
    const canvas = detail.locator("canvas").first();
    await expect.poll(async () => (await paintedRows(canvas)).first).toBeGreaterThanOrEqual(0);
    const rows = await paintedRows(canvas);
    const scale = rows.height / rows.cssHeight;
    expect(rows.first / scale).toBeGreaterThanOrEqual(markerTop - 1);
    expect((rows.height - 1 - rows.last) / scale).toBeGreaterThanOrEqual(markerBottom - 1);
  }
});

test("the waveforms run across the top, and the decks sit either side of the mixer", async ({ page }) => {
  const { a, b } = await twoPlayer(page);
  const laneA = await box(lane(page, "A"));
  const laneB = await box(lane(page, "B"));
  const deckA = await box(a);
  const deckB = await box(b);
  const mixer = await box(page.getByRole("group", { name: "Mixer" }));

  // Deck A's lane over deck B's, both the width of the decks and the mixer
  // together, and both above all three.
  expect(laneB.y).toBeGreaterThanOrEqual(bottom(laneA));
  expect(laneA.width).toBeCloseTo(laneB.width, 0);
  expect(laneA.width).toBeGreaterThan(right(deckB) - deckA.x - 40);
  expect(deckA.y).toBeGreaterThanOrEqual(bottom(laneB));

  // Deck A, the mixer and deck B side by side on one line, the decks alike.
  expect(right(deckA)).toBeLessThanOrEqual(mixer.x);
  expect(deckB.x).toBeGreaterThanOrEqual(right(mixer));
  expect(mixer.y).toBeCloseTo(deckA.y, 0);
  expect(deckB.y).toBeCloseTo(deckA.y, 0);
  expect(deckB.width).toBeCloseTo(deckA.width, 0);
  expect(deckB.height).toBeCloseTo(deckA.height, 0);

  // Each deck reads down the same way: title, overview, phrase bar, controls.
  for (const deck of [a, b]) {
    const title = await box(deck.getByTestId("player-title"));
    const overview = await box(deck.getByTestId("player-overview"));
    const phrase = await box(deck.getByTestId("player-phrase"));
    const controls = await box(deck.getByTestId("player-controls"));
    expect(overview.y).toBeGreaterThan(bottom(title));
    expect(phrase.y).toBeGreaterThanOrEqual(bottom(overview));
    expect(controls.y).toBeGreaterThanOrEqual(bottom(phrase));
  }
});

test("each deck reads Q, MT, CUE and PLAY down one column, then the BPM circle, with its loop and pads on its outer side", async ({ page }) => {
  const { a, b } = await twoPlayer(page, "?writable=1");
  const xOf = async (deck: Locator) => ({
    pads: (await box(deck.getByRole("tablist", { name: "Pad panel" }))).x,
    loop: (await box(deck.getByRole("group", { name: "Beat loop length" }))).x,
    cue: (await box(deck.getByRole("button", { name: "Cue", exact: true }))).x,
    circle: (await box(deck.getByRole("group", { name: "Tempo", exact: true }))).x,
  });
  const one = await xOf(a);
  expect([one.pads, one.loop, one.cue, one.circle]).toEqual([...[one.pads, one.loop, one.cue, one.circle]].sort((p, q) => p - q));
  const two = await xOf(b);
  expect([two.cue, two.circle, two.loop, two.pads]).toEqual([...[two.cue, two.circle, two.loop, two.pads]].sort((p, q) => p - q));

  for (const deck of [a, b]) {
    // Q, MT, CUE and PLAY top to bottom, centred on one column.
    const column = await Promise.all(["Quantize", "Master tempo", "Cue"].map((name) => box(deck.getByRole("button", { name, exact: true })))
      .concat(box(deck.getByRole("button", { name: /^(Play|Pause)$/ }))));
    const centres = column.map((b) => b.x + b.width / 2);
    for (const centre of centres) expect(centre).toBeCloseTo(centres[0] ?? 0, 0);
    expect(column.map((b) => b.y)).toEqual(column.map((b) => b.y).sort((p, q) => p - q));

    // The title row prints the track's own BPM and does not edit it; the
    // circle holds the playing BPM, which does, and the tempo %.
    const trackBpm = deck.getByTestId("player-track-bpm");
    await expect(trackBpm).toHaveText(/^\d+\.\d\d$/);
    await trackBpm.dblclick();
    await expect(deck.getByRole("textbox", { name: "Player tempo in BPM" })).toHaveCount(0);
    const circle = deck.getByRole("group", { name: "Tempo", exact: true });
    await expect(circle.getByTestId("player-bpm")).toHaveText(await trackBpm.innerText());
    await expect(circle.getByTestId("player-tempo-percent")).toHaveText("0.00%");
    await expect(circle.getByRole("button", { name: "Tempo range" })).toHaveText("±6");

    // The pads: A to D down the first column, E to H down the second.
    const pad = (letter: string) => box(deck.getByRole("button", { name: `Hot cue ${letter}`, exact: true }));
    const [padA, padD, padE] = [await pad("A"), await pad("D"), await pad("E")];
    expect(padD.x).toBeCloseTo(padA.x, 0);
    expect(padD.y).toBeGreaterThan(padA.y);
    expect(padE.y).toBeCloseTo(padA.y, 0);
    expect(padE.x).toBeGreaterThan(padA.x);

    // The pad panel's views: MEMORY holds MEMORY and the list, GRID the grid
    // editor, INFO the record, HOT CUE the pads again.
    const tabs = deck.getByRole("tablist", { name: "Pad panel" });
    await expect(tabs.getByRole("tab")).toHaveText(["HOT CUE", "MEMORY", "GRID", "INFO"]);
    await tabs.getByRole("tab", { name: "MEMORY" }).click();
    await expect(deck.getByRole("button", { name: "Set memory cue" })).toBeEnabled();
    await tabs.getByRole("tab", { name: "GRID" }).click();
    await expect(deck.getByRole("button", { name: "Shift the grid earlier" })).toBeEnabled();
    await tabs.getByRole("tab", { name: "HOT CUE" }).click();
    await expect(deck.getByRole("button", { name: "Hot cue A", exact: true })).toBeVisible();

    // A loaded, analysed track can loop; with no loop yet, OUT has nothing to do.
    await expect(deck.getByRole("button", { name: "Loop in" })).toBeEnabled();
    await expect(deck.getByRole("button", { name: "Loop out" })).toBeDisabled();
  }
});

test("GRID lays the grid editor out six across and three down, all of it inside the pad panel", async ({ page }) => {
  const rows: readonly (readonly (string | RegExp)[])[] = [
    ["Mark the downbeat here", "Set the 1st bar here", "Shift the grid earlier", "Shift the grid later", "Adjust all beats", "Adjust beats from here"],
    ["Grid BPM", "Tap the tempo", "Slow the grid", "Speed the grid up", "Double the tempo", "Halve the tempo"],
    ["Undo the last grid edit", "Redo the last grid edit", "Toggle metronome", /^Metronome volume/, "Lock the grid"],
  ];
  // The window's usual width, and its narrowest.
  for (const width of [1280, 1100]) {
    await page.setViewportSize({ width, height: 800 });
    const { a } = await twoPlayer(page);
    const tabs = a.getByRole("tablist", { name: "Pad panel" });
    await tabs.getByRole("tab", { name: "GRID" }).click();
    const panel = await box(tabs);
    const editor = a.getByRole("region", { name: "Beat grid" });
    // `exact` holds for the names and is moot for the metronome's pattern.
    const placed = await Promise.all(rows.map((row) => Promise.all(row.map((name) => box(editor.getByLabel(name, { exact: true }))))));
    placed.forEach((row, at) => {
      for (const [column, control] of row.entries()) {
        // Nothing past the panel's edge or under its tabs, where it would be cut off.
        expect(control.x).toBeGreaterThanOrEqual(panel.x - 0.5);
        expect(right(control)).toBeLessThanOrEqual(right(panel) + 0.5);
        expect(bottom(control)).toBeLessThanOrEqual(panel.y);
        // One row, its columns in order and under the top row's.
        expect(control.y).toBeCloseTo(row[0]?.y ?? 0, 0);
        expect(control.x).toBeCloseTo(placed[0]?.[column]?.x ?? 0, 0);
        if (column > 0) expect(control.x).toBeGreaterThan(row[column - 1]?.x ?? 0);
      }
      if (at > 0) expect(row[0]?.y ?? 0).toBeGreaterThan(bottom(placed[at - 1]?.[0] ?? panel));
    });
  }
});

test("a drag on the overview is a silent needle search, and one on the detail waveform is heard", async ({ page }) => {
  const { a } = await twoPlayer(page);
  const sounds = () => page.evaluate(() => window.__scrubSounds ?? []);
  const across = async (box: { x: number; y: number; width: number; height: number } | null, from: number, to: number) => {
    if (!box) throw new Error("no waveform");
    const y = box.y + box.height / 2;
    await page.mouse.move(box.x + box.width * from, y);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * to, y, { steps: 6 });
    await page.mouse.up();
  };
  await across(await a.getByTestId("player-overview").boundingBox(), 0.2, 0.4);
  await expect.poll(sounds).toEqual(["silent"]);
  await across(await lane(page, "A").getByTestId("player-detail").boundingBox(), 0.6, 0.4);
  await expect.poll(sounds).toEqual(["silent", "audible"]);
});

test("a vertical drag on the BPM circle moves the tempo through its range, up faster, with no fader", async ({ page }) => {
  const { a } = await twoPlayer(page);
  const circle = a.getByRole("group", { name: "Tempo", exact: true });
  const percent = circle.getByTestId("player-tempo-percent");
  const drag = async (pixels: number) => {
    const at = await box(circle);
    const [x, y] = [at.x + at.width / 2, at.y + at.height / 2];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x, y + pixels / 2, { steps: 4 });
    await page.mouse.move(x, y + pixels, { steps: 4 });
    // The circle is the control: no fader opens beside it.
    await expect(page.getByRole("slider", { name: "Tempo" })).toHaveCount(0);
    await page.mouse.up();
  };

  // 120pt covers the range end to end, so a quarter of that is half of ±6.
  await drag(-30);
  await expect(percent).toHaveText("+3.00%");
  await drag(60);
  await expect(percent).toHaveText("-3.00%");
  // A wider range moves further for the same drag: -3% is -0.3 of ±10.
  await circle.getByRole("button", { name: "Tempo range" }).click();
  await expect(circle.getByRole("button", { name: "Tempo range" })).toHaveText("±10");
  await drag(-30);
  await expect(percent).toHaveText("+2.00%");
});

test("a double click on the circle's BPM types the playing BPM, and one on its % sets the tempo back to 0%", async ({ page }) => {
  const { a } = await twoPlayer(page);
  const circle = a.getByRole("group", { name: "Tempo", exact: true });
  const trackBpm = Number(await a.getByTestId("player-track-bpm").innerText());
  await circle.getByTestId("player-bpm").dblclick();
  const input = circle.getByRole("textbox", { name: "Player tempo in BPM" });
  await input.fill((trackBpm * 1.05).toFixed(2));
  await input.press("Enter");
  await expect(circle.getByTestId("player-tempo-percent")).toHaveText("+5.00%");
  await expect(circle.getByTestId("player-bpm")).toHaveText((trackBpm * 1.05).toFixed(2));
  // The title row keeps the track's own BPM.
  await expect(a.getByTestId("player-track-bpm")).toHaveText(trackBpm.toFixed(2));

  await circle.getByTestId("player-tempo-percent").dblclick();
  await expect(circle.getByTestId("player-tempo-percent")).toHaveText("0.00%");
  await expect(circle.getByTestId("player-bpm")).toHaveText(trackBpm.toFixed(2));
});

test("the BPM circle's marker turns while the deck plays", async ({ page }) => {
  const { a } = await twoPlayer(page);
  const angle = () => a.locator("[class*='jogTurn']").evaluate((el) => el.style.rotate);
  const before = await angle();
  await a.getByRole("button", { name: "Play", exact: true }).click();
  await expect.poll(angle).not.toBe(before);
});

test("Display Tempo slider puts the slider in the circle's place, under the BPM and %, and covers nothing", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("rbl.preferences", JSON.stringify({ view: { tempoSlider: true } })));
  const { a, b } = await twoPlayer(page);
  const overlaps = (p: Box, q: Box) => p.x < right(q) && q.x < right(p) && p.y < bottom(q) && q.y < bottom(p);
  for (const deck of [a, b]) {
    await expect(deck.getByRole("group", { name: "Tempo", exact: true })).toHaveCount(0);
    const sliderPanel = deck.getByRole("complementary", { name: "Tempo slider" });
    const slider = await box(sliderPanel);
    expect(slider.width).toBeCloseTo(await token(page, "--s-dual-jog"), 0);
    const q = await box(deck.getByRole("button", { name: "Quantize" }));
    expect(slider.x).toBeGreaterThanOrEqual(right(q));
    for (const other of [
      q, await box(deck.getByTestId("player-overview")), await box(deck.getByRole("group", { name: "Beat loop length" })),
      await box(deck.getByRole("tablist", { name: "Pad panel" })),
    ]) {
      expect(overlaps(slider, other)).toBe(false);
    }
    // The playing BPM and the % over the slider.
    expect(bottom(await box(deck.getByTestId("player-bpm")))).toBeLessThanOrEqual(slider.y);
    await expect(deck.getByTestId("player-tempo-percent")).toHaveText("0.00%");
    // MT stays in the transport column; the slider has no MASTER TEMPO of its own.
    await expect(deck.getByRole("button", { name: "Master tempo" })).toHaveCount(1);
    await expect(sliderPanel.getByRole("button", { name: "Master tempo" })).toHaveCount(0);
    // The pads keep room for a cue's name even with the slider showing.
    expect((await box(deck.getByRole("button", { name: "Hot cue A", exact: true }))).width).toBeGreaterThanOrEqual(100);
  }
  // Deck A's column is its last, beside the mixer.
  const sliderA = await box(a.getByRole("complementary", { name: "Tempo slider" }));
  expect(right(sliderA)).toBeLessThanOrEqual((await box(page.getByRole("group", { name: "Mixer" }))).x);
});

test("the control row loops the chosen number of beats, and the steps resize it", async ({ page }) => {
  const { a } = await twoPlayer(page, "?writable=1");
  const row = a.getByTestId("player-controls");
  await row.getByRole("button", { name: "Shorter loop" }).click();
  await expect(row.getByRole("button", { name: "2 beat loop" })).toBeVisible();

  // AU: IN starts a two-beat loop from the head; the field and both ends light.
  await row.getByRole("button", { name: "Loop in" }).click();
  // The length field, by its place: lit it is "Exit loop", unlit "4 beat loop".
  const exit = row.getByRole("group", { name: "Beat loop length" }).getByRole("button").nth(1);
  await expect(exit).toHaveAttribute("aria-pressed", "true");
  await expect(row.getByRole("button", { name: "Loop out" })).toBeEnabled();

  // A step changes the length of the playing loop, and the loop plays on.
  await row.getByRole("button", { name: "Longer loop" }).click();
  await expect(exit).toHaveText("4");

  // OUT with no IN waiting exits; the range stays for a RELOOP.
  await row.getByRole("button", { name: "Loop out" }).click();
  await expect(row.getByRole("button", { name: "4 beat loop" })).toHaveAttribute("aria-pressed", "false");
  await expect(row.getByRole("button", { name: "Loop out" })).toBeEnabled();

  // MA: IN and OUT by hand.
  const manual = row.getByRole("button", { name: "MA", exact: true });
  await manual.click();
  await expect(manual).toHaveAttribute("aria-pressed", "true");
  // IN waits for its OUT, lit.
  await row.getByRole("button", { name: "Loop in" }).click();
  await expect(row.getByRole("button", { name: "Loop in" })).toHaveAttribute("data-on", "true");
  // A change of mode drops the waiting IN.
  await row.getByRole("button", { name: "AU", exact: true }).click();
  await expect(row.getByRole("button", { name: "Loop in" })).not.toHaveAttribute("data-on");
  await manual.click();

  // OUT, with the head moved on from IN, plays the loop between them.
  await page.getByRole("group", { name: "Deck A transport" }).getByRole("button", { name: "Play", exact: true }).click();
  await row.getByRole("button", { name: "Loop in" }).click();
  await page.waitForTimeout(1_500);
  await row.getByRole("button", { name: "Loop out" }).click();
  await expect(a.getByTestId("player-overview").locator('[class*="loopBand"][data-active]')).toHaveCount(1);
  // The field lights for the auto beat loop only, so a manual loop leaves it
  // unlit (rekordbox's LoopController::updateLoopState; see Player's beatLoop).
  await expect(exit).toHaveAttribute("aria-pressed", "false");
});

// The release run on 2026-10-14 failed the test above on a slow runner: its
// manual loop's OUT snapped to the fourth beat, so the loop matched the auto
// beat loop's range exactly and the field lit as if it were that loop.
test("a manual loop on the same beats as the last auto beat loop leaves the field unlit", async ({ page }) => {
  const { a } = await twoPlayer(page, "?writable=1");
  const row = a.getByTestId("player-controls");
  await expect(row.getByRole("button", { name: "4 beat loop" })).toBeVisible();

  // AU: four beats from the head, then OUT exits it.
  await row.getByRole("button", { name: "Loop in" }).click();
  // The length field, by its place: lit it is "Exit loop", unlit "4 beat loop".
  const exit = row.getByRole("group", { name: "Beat loop length" }).getByRole("button").nth(1);
  await expect(exit).toHaveAttribute("aria-pressed", "true");
  await row.getByRole("button", { name: "Loop out" }).click();
  await expect(row.getByRole("button", { name: "4 beat loop" })).toHaveAttribute("aria-pressed", "false");

  // MA: IN at the same head, four beats on, OUT: the same four beats.
  await row.getByRole("button", { name: "MA", exact: true }).click();
  await row.getByRole("button", { name: "Loop in" }).click();
  // Deck A's, which the transport above the decks carries.
  await page.getByRole("button", { name: "Beat jump forward" }).first().click();
  await row.getByRole("button", { name: "Loop out" }).click();
  await expect(a.getByTestId("player-overview").locator('[class*="loopBand"][data-active]')).toHaveCount(1);
  await expect(exit).toHaveAttribute("aria-pressed", "false");
});

test("beat jump moves an active loop and keeps the head within it", async ({ page }) => {
  const { a } = await twoPlayer(page, "?writable=1");
  const read = () => page.evaluate(() => (window as unknown as {
    __deckSeconds: () => { a: number; aLoopIn: number; aLoopOut: number; loopingA: boolean };
  }).__deckSeconds());
  // Put the loop away from the track boundary, then start it while playing.
  await page.getByRole("button", { name: "Beat jump forward" }).first().click();
  await page.getByRole("button", { name: "Play", exact: true }).first().click();
  await a.getByTestId("player-controls").getByRole("button", { name: "4 beat loop" }).click();
  await expect.poll(async () => (await read()).loopingA).toBe(true);
  const loopField = a.getByTestId("player-controls")
    .getByRole("group", { name: "Beat loop length" }).getByRole("button").nth(1);
  await expect(loopField).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("group", { name: "Deck A transport" })
    .getByRole("button", { name: "Pause", exact: true }).click();
  const before = await read();
  await page.getByRole("button", { name: "Beat jump forward" }).first().click();
  await expect.poll(async () => (await read()).aLoopIn).toBeGreaterThan(before.aLoopIn + 1);
  const after = await read();
  expect(after.loopingA).toBe(true);
  await expect(loopField).toHaveAttribute("aria-pressed", "true");
  expect(after.aLoopOut - after.aLoopIn).toBeCloseTo(before.aLoopOut - before.aLoopIn, 1);
  expect(after.a).toBeGreaterThanOrEqual(after.aLoopIn);
  expect(after.a).toBeLessThan(after.aLoopOut);
  expect(after.a - after.aLoopIn).toBeCloseTo(before.a - before.aLoopIn, 1);
  await page.getByRole("button", { name: "Beat jump forward" }).first().click();
  await expect.poll(async () => (await read()).aLoopIn).toBeGreaterThan(after.aLoopIn + 1);
  const twice = await read();
  expect(twice.a - twice.aLoopIn).toBeCloseTo(before.a - before.aLoopIn, 1);
  await page.getByRole("button", { name: "Beat jump back" }).first().click();
  await expect.poll(async () => (await read()).aLoopIn).toBeLessThan(twice.aLoopIn - 1);
  const back = await read();
  expect(back.a - back.aLoopIn).toBeCloseTo(before.a - before.aLoopIn, 1);
  await page.getByRole("button", { name: "Beat jump size" }).first().click();
  await page.getByRole("menu", { name: "Beat jump size" })
    .getByRole("menuitemradio", { name: "8Beats" }).click();
  await page.getByRole("button", { name: "Beat jump forward" }).first().click();
  await expect.poll(async () => (await read()).aLoopIn).toBeGreaterThan(back.aLoopIn + 3);
  expect((await read()).loopingA).toBe(true);
  await expect(loopField).toHaveAttribute("aria-pressed", "true");
});

test("beat jump without a loop moves the head and does not start a loop", async ({ page }) => {
  await twoPlayer(page, "?writable=1");
  const read = () => page.evaluate(() => (window as unknown as {
    __deckSeconds: () => { a: number; loopingA: boolean };
  }).__deckSeconds());
  const before = await read();
  await page.getByRole("button", { name: "Beat jump forward" }).first().click();
  await expect.poll(async () => (await read()).a).toBeGreaterThan(before.a + 1);
  expect((await read()).loopingA).toBe(false);
});

// rekordbox 7.2.11's AutoBeatLoopController labels, which ‹ and › step
// through and stop at; the manual gives the same 1/64 to 512 (issue #241).
const REKORDBOX_LOOP_LENGTHS = [
  "1/64", "1/32", "1/16", "1/8", "1/4", "1/2", "1", "2", "4", "8", "16", "32", "64", "128", "256", "512",
];

test("on both decks the loop length steps through rekordbox's 1/64 to 512 beats, the readout following each step", async ({ page }) => {
  const { a, b } = await twoPlayer(page);
  for (const deck of [a, b]) {
    const row = deck.getByTestId("player-controls");
    const field = row.getByRole("group", { name: "Beat loop length" }).getByRole("button", { name: /beat loop$/ });
    const shorter = row.getByRole("button", { name: "Shorter loop" });
    const longer = row.getByRole("button", { name: "Longer loop" });
    await expect(field).toHaveText("4");
    // Down from 4 to the shortest, one halving a click.
    for (const label of REKORDBOX_LOOP_LENGTHS.slice(0, REKORDBOX_LOOP_LENGTHS.indexOf("4")).reverse()) {
      await shorter.click();
      await expect(field).toHaveText(label);
    }
    await expect(shorter).toBeDisabled();
    // Then up through every length to the longest.
    for (const label of REKORDBOX_LOOP_LENGTHS.slice(1)) {
      await longer.click();
      await expect(field).toHaveText(label);
    }
    await expect(longer).toBeDisabled();
  }
});

test("one zoom cluster and DUAL CONTROL sit at the waveforms' left, and the zoom moves both decks", async ({ page }) => {
  const { a, b } = await twoPlayer(page);
  const laneA = await box(lane(page, "A"));
  const laneB = await box(lane(page, "B"));
  const zoomIn = await box(page.getByRole("button", { name: "Zoom in" }));
  const zoomOut = await box(page.getByRole("button", { name: "Zoom out" }));
  const dual = await box(page.getByRole("button", { name: "Dual control" }));
  for (const tool of [zoomIn, zoomOut, dual]) {
    expect(right(tool)).toBeLessThanOrEqual(laneA.x);
    expect(tool.y).toBeGreaterThanOrEqual(laneA.y);
    expect(bottom(tool)).toBeLessThanOrEqual(bottom(laneB));
  }
  expect(zoomOut.y).toBeGreaterThan(zoomIn.y);
  // None inside either deck.
  await expect(a.getByRole("button", { name: "Zoom in" })).toHaveCount(0);
  await expect(b.getByRole("button", { name: "Zoom in" })).toHaveCount(0);

  // Pressing it zooms both decks: fewer beats in both windows after a zoom in.
  const beats = (deck: "A" | "B") =>
    lane(page, deck).getByTestId("player-detail").locator("span[style*='left']").count();
  const beforeA = await beats("A");
  const beforeB = await beats("B");
  expect(beforeA).toBeGreaterThan(4);
  await page.getByRole("button", { name: "Zoom in" }).click();
  await expect.poll(() => beats("A")).toBeLessThan(beforeA);
  await expect.poll(() => beats("B")).toBeLessThan(beforeB);
});

test("an empty sleeve shows the record in every layout, and the row's too", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  const choose = async (layout: string) => {
    await page.getByRole("button", { name: "Layout" }).click();
    await page.getByRole("menuitemradio", { name: layout }).click();
  };
  // The record is one asset: `design/icons/ui/record.svg`, a disc 86% of its
  // square with a hole 24% across, drawn in the same colour on the same well
  // wherever a sleeve has no artwork. Its path is what says it is that asset.
  const RECORD = "M50 7a43 43 0 1 0 0 86 43 43 0 0 0 0-86zm0 31a12 12 0 1 0 0 24 12 12 0 0 0 0-24z";
  const record = async (sleeve: Locator) => {
    const svg = sleeve.locator("svg").first();
    await expect(svg).toBeVisible();
    expect(await svg.locator("path").getAttribute("d")).toBe(RECORD);
    const disc = await box(svg);
    const well = await box(sleeve);
    expect(disc.width).toBeCloseTo(well.width, 0);
    expect(disc.height).toBeCloseTo(well.height, 0);
    const colours = await svg.evaluate((el) => ({
      disc: getComputedStyle(el).color,
      well: getComputedStyle(el.parentElement as HTMLElement).backgroundColor,
    }));
    return colours;
  };
  const same = (a: { disc: string; well: string }, b: { disc: string; well: string }) => {
    expect(a.disc).toBe(b.disc);
    expect(a.well).toBe(b.well);
  };

  await choose("1 PLAYER");
  const one = await record(page.getByRole("button", { name: "Load the selected track" }));
  await choose("SIMPLE PLAYER");
  const simple = await record(page.getByRole("button", { name: "Load the selected track" }));
  same(one, simple);
  await choose("2 PLAYER");
  const sleeves = page.getByRole("button", { name: "Load the selected track" });
  await expect(sleeves).toHaveCount(2);
  same(one, await record(sleeves.first()));
  same(one, await record(sleeves.last()));

  // And the track list's cell without artwork draws the same record.
  const cell = page.locator('[role="gridcell"][data-col="artwork"]').first();
  expect(await cell.locator("svg path").getAttribute("d")).toBe(RECORD);
  const row = await cell.locator("svg").evaluate((el) => getComputedStyle(el).color);
  expect(row).toBe(one.disc);

  // Loading a track that has no artwork keeps the record under the eject.
  await page.locator('[role="gridcell"][data-col="title"]').first().dblclick();
  const loaded = page.getByRole("button", { name: "Eject" }).first();
  expect(await loaded.locator("svg").first().locator("path").getAttribute("d")).toBe(RECORD);
});

/**
 * BEAT SYNC and Q on: deck B stays on the master's beat. Both decks hold the
 * same track, so "on the beat" is a distance between the two heads of whole
 * beats. The mock counts frames, so this reads them, not the screen.
 */
test("a synced deck with Q on stays on the master's beat after jumps and in a loop", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitemradio", { name: "2 PLAYER" }).click();
  const first = page.locator('[role="gridcell"][data-col="title"]').first();
  await first.dblclick();
  await first.click({ button: "right" });
  const menu = page.getByRole("menu", { name: "Track" });
  await menu.getByRole("menuitem", { name: "Load", exact: true }).hover();
  await menu.getByRole("menuitem", { name: "Load track to player 2" }).click();
  const b = page.getByRole("region", { name: "Preview player B" });
  await expect(b.getByTestId("player-title")).not.toHaveText("");

  /** How far B is from A's beat, in seconds: 0 is on it. */
  const offBeat = () =>
    page.evaluate(() => {
      const { a, b, beat } = (window as unknown as {
        __deckSeconds: () => { a: number; b: number; beat: number };
      }).__deckSeconds();
      const into = (((a - b) % beat) + beat) % beat;
      return Math.min(into, beat - into);
    });

  // A is the master by default and Q is on: B follows.
  await b.getByRole("button", { name: "Beat sync" }).click();
  await expect(b.getByRole("button", { name: "Beat sync" })).toHaveAttribute("aria-pressed", "true");
  const play = page.getByRole("button", { name: "Play", exact: true });
  await play.first().click();
  await page.waitForTimeout(700);
  await play.first().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(0.012);

  // FINE jumps on the master take it off B's beat; the lock brings B back.
  const sizes = page.getByRole("button", { name: "Beat jump size" });
  await sizes.first().click();
  await page.getByRole("menu", { name: "Beat jump size" }).getByRole("menuitemradio", { name: "Fine" }).click();
  const forward = page.getByRole("button", { name: "Beat jump forward" });
  for (let n = 0; n < 8; n++) await forward.first().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(0.012);

  // A FINE jump on B lands back on the beat.
  await sizes.last().click();
  await page.getByRole("menu", { name: "Beat jump size" }).getByRole("menuitemradio", { name: "Fine" }).click();
  for (let n = 0; n < 8; n++) await forward.last().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(0.012);

  // A hand-made loop on B, from Player B's LOOP IN and LOOP OUT keys. IN and
  // OUT go on whole beats, so B is on the beat through each repeat.
  await page.keyboard.press("Shift+I");
  await page.waitForTimeout(900);
  await page.keyboard.press("Shift+O");
  await expect.poll(() => page.evaluate(() => (window as unknown as {
    __deckSeconds: () => { looping: boolean };
  }).__deckSeconds().looping)).toBe(true);
  for (let n = 0; n < 5; n++) {
    await page.waitForTimeout(400);
    await expect.poll(offBeat, { timeout: 1000 }).toBeLessThan(0.012);
  }
});

/**
 * BEAT SYNC across a load and a restart, as rekordbox 7 does it
 * [OBS chris-win11, parity/issue-128/values-sync-on-load.txt]: PLAY on a
 * synced deck starts on the master's beat with Q off as well as on, a track
 * loaded while the deck plays carries on in phase, and a new track on the
 * master deck hands MASTER to the other one. Q stays off on B throughout, so
 * the Q-on phase lock cannot be what puts B on the beat.
 *
 * On the beat, for a deck with Q off. The held start is timed from the
 * master's head as the page last heard it, and without Q there is no lock to
 * take out what that costs: about 15 ms late on the mock, against up to half
 * a beat (some 240 ms here) off without the sync.
 */
const ON_BEAT = 0.025;

async function syncedPair(page: Page, { quantize = false, syncType = "beat" } = {}) {
  if (syncType !== "beat") {
    await page.addInitScript((type) =>
      localStorage.setItem("rbl.preferences", JSON.stringify({ advanced: { syncType: type } })), syncType);
  }
  await page.goto("/");
  await expect(page.getByTestId("browser-title")).toContainText("Tracks)");
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitemradio", { name: "2 PLAYER" }).click();
  const titles = page.locator('[role="gridcell"][data-col="title"]');
  // Two rows with the same BPM: the mock deck counts frames at the file's
  // own speed, so two tracks stay in phase only when their BPMs agree.
  const bpms = await page.locator('[role="gridcell"][data-col="bpm"]').allTextContents();
  const first = bpms.findIndex((bpm, n) => bpm.trim() !== "" && bpms.indexOf(bpm, n + 1) > n);
  expect(first).toBeGreaterThanOrEqual(0);
  const twin = bpms.indexOf(bpms[first] ?? "", first + 1);
  await titles.nth(first).dblclick();
  const toB = async (row: number) => {
    await titles.nth(row).click({ button: "right" });
    const menu = page.getByRole("menu", { name: "Track" });
    await menu.getByRole("menuitem", { name: "Load", exact: true }).hover();
    await menu.getByRole("menuitem", { name: "Load track to player 2" }).click();
  };
  await toB(first);
  const a = page.getByRole("region", { name: "Preview player", exact: true });
  const b = page.getByRole("region", { name: "Preview player B" });
  await expect(b.getByTestId("player-title")).not.toHaveText("");
  const q = b.getByRole("button", { name: "Quantize" });
  if (!quantize) await q.click();
  await expect(q).toHaveAttribute("aria-pressed", String(quantize));
  await b.getByRole("button", { name: "Beat sync" }).click();
  await expect(b.getByRole("button", { name: "Beat sync" })).toHaveAttribute("aria-pressed", "true");

  const seconds = () =>
    page.evaluate(() => (window as unknown as {
      __deckSeconds: () => { a: number; b: number; beat: number; beatA: number; playingB: boolean };
    }).__deckSeconds());
  /** How far B is from A's beat, in seconds of B's track: 0 is on it. */
  const offBeat = async () => {
    const { a: atA, b: atB, beat, beatA } = await seconds();
    const phase = (at: number, length: number) => (((at / length) % 1) + 1) % 1;
    const gap = phase(atA, beatA) - phase(atB, beat);
    return Math.abs(gap - Math.round(gap)) * beat;
  };
  return {
    a, b, titles, bpms, first, twin, toB, seconds, offBeat,
    play: page.getByRole("button", { name: "Play", exact: true }),
  };
}

/** PLAY from a stop, a part of a beat after A: only the sync can line it up. */
async function startsOnBeat(page: Page, { play, offBeat }: Awaited<ReturnType<typeof syncedPair>>) {
  await play.first().click();
  await page.waitForTimeout(700);
  await play.last().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(ON_BEAT);
}

test("PLAY on a synced deck starts on the master's beat with Q off", async ({ page }) => {
  const { play, offBeat } = await syncedPair(page);
  await play.first().click();
  // Started a part of a beat after A, so only the sync can line it up.
  await page.waitForTimeout(700);
  await play.last().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(ON_BEAT);
  // Restarted from the cue point: CUE stops and rewinds, PLAY starts again.
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "Cue", exact: true }).last().click();
  await page.waitForTimeout(450);
  await play.last().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(ON_BEAT);
});

test("a track loaded onto a playing synced deck carries on in phase", async ({ page }) => {
  const { b, play, toB, twin, titles, seconds, offBeat } = await syncedPair(page);
  await play.first().click();
  await page.waitForTimeout(700);
  await play.last().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(ON_BEAT);
  await page.waitForTimeout(450);
  const title = (await titles.nth(twin).textContent()) ?? "";
  await toB(twin);
  await expect(b.getByTestId("player-title")).toHaveText(title);
  // Still playing, the new track from its start, and on A's beat.
  await expect.poll(async () => (await seconds()).playingB, { timeout: 3000 }).toBe(true);
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(ON_BEAT);
  await expect(b.getByRole("button", { name: "Beat sync" })).toHaveAttribute("aria-pressed", "true");
});

/*
 * BPM SYNC in Preferences. rekordbox 7's BPM SYNC behaviour starts PLAY with
 * the same beat-synced trigger, reading no quantize setting [OBS static,
 * rekordbox 7.2.19 arm64: BpmSyncBehavior::onPlayWithSyncReq @0x102b71080 ->
 * SlavePlayerFunctions::triggerWithBeatSync @0x102908398], so B starts on A's
 * beat with Q on and with Q off.
 */
test("PLAY on a BPM SYNC deck with Q on starts on the master's beat", async ({ page }) => {
  const { play, offBeat } = await syncedPair(page, { quantize: true, syncType: "bpm" });
  await play.first().click();
  await page.waitForTimeout(700);
  // Both heads, read every few ms from the press on. The mock moves both by
  // the same time at each step, so once B runs, a step in which B moves more
  // or less than A is a jump: the Q lock pulling a deck that started off the
  // beat onto it. Started on the beat, B is never moved.
  const heads = page.evaluate(async () => {
    const read = (window as unknown as {
      __deckSeconds: () => { a: number; b: number; playingB: boolean };
    }).__deckSeconds;
    const out: { a: number; b: number; playing: boolean }[] = [];
    const end = performance.now() + 1500;
    while (performance.now() < end) {
      const { a, b, playingB } = read();
      out.push({ a, b, playing: playingB });
      await new Promise((done) => setTimeout(done, 5));
    }
    return out;
  });
  await play.last().click();
  const all = await heads;
  const steps = all.filter(({ a }, n) => n > 0 && a !== all[n - 1]!.a);
  const running = steps.filter(({ playing, b }, n) => playing && n > 0 && b !== steps[n - 1]!.b);
  // From B's second step: its first counts from its held start, not A's step.
  const moves = running.slice(1).map((now, n) => {
    const before = running[n]!;
    return Math.abs(now.b - before.b - (now.a - before.a));
  });
  expect(moves.length).toBeGreaterThan(5);
  // A loaded machine can start the held deck a few ms late and the lock then
  // trims that; a deck started off the beat jumps some 200 ms here.
  expect(Math.max(...moves)).toBeLessThan(0.05);
  expect(await offBeat()).toBeLessThan(ON_BEAT);
});

test("BPM SYNC with Q on matches the tempo and leaves the beat alone: a jump off the master's beat stays off it", async ({ page }) => {
  const { play, offBeat } = await syncedPair(page, { quantize: true, syncType: "bpm" });
  await play.first().click();
  await page.waitForTimeout(700);
  await play.last().click();
  await expect.poll(offBeat, { timeout: 3000 }).toBeLessThan(ON_BEAT);
  // Eight FINE jumps on B take it 80 ms off A's beat. BEAT SYNC with Q on
  // lands each jump back on the master's beat; BPM SYNC has no lock, so B
  // stays where the jumps put it.
  const sizes = page.getByRole("button", { name: "Beat jump size" });
  await sizes.last().click();
  await page.getByRole("menu", { name: "Beat jump size" }).getByRole("menuitemradio", { name: "Fine" }).click();
  const forward = page.getByRole("button", { name: "Beat jump forward" });
  for (let n = 0; n < 8; n++) await forward.last().click();
  await page.waitForTimeout(1500);
  expect(await offBeat()).toBeGreaterThan(2 * ON_BEAT);
});

test("PLAY on a BPM SYNC deck with Q off starts on the master's beat", async ({ page }) => {
  await startsOnBeat(page, await syncedPair(page, { syncType: "bpm" }));
});

test("a new track on the master deck hands MASTER to the other deck", async ({ page }) => {
  const { a, b, titles, bpms, first, toB, play } = await syncedPair(page);
  // A plays first, so A is the master [rekordbox 7.2.18 manual p.121].
  await play.first().click();
  const bpmA = a.getByTestId("player-bpm");
  const bpmB = b.getByTestId("player-bpm");
  const master = Number(bpms[first]);
  // A track of another tempo on B: it follows A, so it shows A's BPM.
  const other = bpms.findIndex((bpm) => bpm.trim() !== "" && Number(bpm) !== master);
  expect(other).toBeGreaterThanOrEqual(0);
  await toB(other);
  await expect(b.getByTestId("player-title")).toHaveText((await titles.nth(other).textContent()) ?? "");
  await expect.poll(async () => Number(await bpmB.innerText())).toBeCloseTo(master, 1);
  await expect(a.getByRole("button", { name: "Sync master" })).toHaveAttribute("aria-pressed", "true");

  // The same track on A: MASTER moves to B, which keeps the tempo it had.
  await titles.nth(other).dblclick();
  await expect(a.getByTestId("player-title")).toHaveText((await titles.nth(other).textContent()) ?? "");
  await expect(b.getByRole("button", { name: "Sync master" })).toHaveAttribute("aria-pressed", "true");
  await expect(a.getByRole("button", { name: "Sync master" })).toHaveAttribute("aria-pressed", "false");
  await expect.poll(async () => Number(await bpmA.innerText())).toBeCloseTo(Number(bpms[other]), 1);
  expect(Number(await bpmB.innerText())).toBeCloseTo(master, 1);
});

test("MASTER pressed on the master hands it to the other playing deck, and back", async ({ page }) => {
  const { a, b } = await twoPlayer(page);
  const play = (deck: Locator) => deck.getByRole("button", { name: "Play", exact: true });
  const masterA = a.getByRole("button", { name: "Sync master" });
  const masterB = b.getByRole("button", { name: "Sync master" });
  // A plays first, so A is the master. With B stopped, A's MASTER keeps it.
  await play(a).click();
  await expect(masterA).toHaveAttribute("aria-pressed", "true");
  await masterA.click();
  await expect(masterA).toHaveAttribute("aria-pressed", "true");
  await expect(masterB).toHaveAttribute("aria-pressed", "false");

  // Both playing: either deck's MASTER swaps the two. B counts as playing
  // once the engine says so, a tick after the press.
  await play(b).click();
  await expect(b.getByRole("button", { name: "Pause", exact: true })).toBeVisible();
  await page.waitForTimeout(500);
  await masterA.click();
  await expect(masterB).toHaveAttribute("aria-pressed", "true");
  await expect(masterA).toHaveAttribute("aria-pressed", "false");
  await masterB.click();
  await expect(masterA).toHaveAttribute("aria-pressed", "true");
  await expect(masterB).toHaveAttribute("aria-pressed", "false");
  await masterB.click();
  await expect(masterB).toHaveAttribute("aria-pressed", "true");
});

test("each deck's Master Tempo comes back after a restart, and a load keeps it", async ({ page }) => {
  const { a, b } = await twoPlayer(page);
  const mt = (deck: Locator) => deck.getByRole("button", { name: "Master tempo" });
  await expect(mt(a)).toHaveAttribute("aria-pressed", "false");
  await expect(mt(b)).toHaveAttribute("aria-pressed", "false");
  await mt(b).click();
  await expect(mt(b)).toHaveAttribute("aria-pressed", "true");
  await expect.poll(() => page.evaluate(() => {
    // SAFETY: the session is the app's own JSON, read back as it wrote it.
    const session = JSON.parse(localStorage.getItem("rbl.session") ?? "{}") as { masterTempoB?: boolean };
    return session.masterTempoB;
  })).toBe(true);

  // A restart, then both decks loaded again: the engine opens them with
  // Master Tempo off, and B's must not follow it.
  const again = await twoPlayer(page);
  await expect(mt(again.b)).toHaveAttribute("aria-pressed", "true");
  await expect(mt(again.a)).toHaveAttribute("aria-pressed", "false");
  await again.b.getByRole("button", { name: "Play", exact: true }).click();
  await page.waitForTimeout(500);
  await expect(mt(again.b)).toHaveAttribute("aria-pressed", "true");
});

/** The zoom each deck was last given, in bars, as the session stores it. */
const zoomOf = (page: Page) => page.evaluate(() => {
  const raw = localStorage.getItem("rbl.session") ?? "{}";
  return (JSON.parse(raw) as { waveformZoom?: { a?: number; b?: number } }).waveformZoom ?? {};
});

test("the wheel over either deck zooms both, and RST puts both back (#602)", async ({ page }) => {
  // rekordbox 7.2.19: `PlayerWaveView::mouseWheelMove` @0x100c93584 hands a
  // wheel step to `WaveViewArea::triggerZoomInOut` @0x100c936e0, which steps
  // deck A and deck B, as + and − do; RST calls `PlayerWaveView::zoomReset`
  // on both (`WaveViewArea::buttonClicked` @0x100c95708).
  await twoPlayer(page);
  await expect.poll(() => zoomOf(page)).toEqual({ a: 12, b: 12 });

  await lane(page, "B").getByTestId("player-detail").hover();
  await page.mouse.wheel(0, -120);
  await expect.poll(() => zoomOf(page)).toEqual({ a: 8, b: 8 });
  // Out over deck A: however far the gesture goes, the two move together.
  await lane(page, "A").getByTestId("player-detail").hover();
  await page.mouse.wheel(0, 120);
  await page.mouse.wheel(0, 120);
  await expect.poll(async () => (await zoomOf(page)).a ?? 0).toBeGreaterThan(8);
  const out = await zoomOf(page);
  expect(out.b).toBe(out.a);
  await page.getByRole("button", { name: "Reset zoom" }).click();
  await expect.poll(() => zoomOf(page)).toEqual({ a: 12, b: 12 });

  // 1 PLAYER zooms deck A alone; back in 2 PLAYER the pair steps from where
  // each deck is, and RST brings both to the default.
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitemradio", { name: "1 PLAYER" }).click();
  await page.getByRole("button", { name: "Zoom in", exact: true }).click();
  await expect.poll(() => zoomOf(page)).toEqual({ a: 8, b: 12 });
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitemradio", { name: "2 PLAYER" }).click();
  await page.getByRole("button", { name: "Zoom in", exact: true }).click();
  await expect.poll(() => zoomOf(page)).toEqual({ a: 4, b: 8 });
  await page.getByRole("button", { name: "Reset zoom" }).click();
  await expect.poll(() => zoomOf(page)).toEqual({ a: 12, b: 12 });
});

test("an empty hot cue pad on either deck sets that hot cue (#602), and a set one drags to another pad", async ({ page }) => {
  // rekordbox: "If it is empty, click it to save the Hot Cue point"
  // (rekordbox 7.2.18 manual p.73).
  const { b } = await twoPlayer(page, "?writable=1");
  const pad = b.getByRole("button", { name: "Hot cue H", exact: true });
  await expect(pad).not.toHaveAttribute("data-set");
  await pad.click();
  await expect(pad).toHaveAttribute("data-set", "");

  // Dragged onto an empty pad, the cue moves there, as in the cue list.
  const empty = b.getByRole("button", { name: "Hot cue G", exact: true });
  await expect(empty).not.toHaveAttribute("data-set");
  await pad.dragTo(empty);
  await expect(empty).toHaveAttribute("data-set", "");
  await expect(pad).not.toHaveAttribute("data-set");
});

test("two-deck RST resets both zooms and never plays or pauses (#832)", async ({ page }) => {
  await twoPlayer(page);
  const playing = () => page.getByRole("button", { name: "Pause", exact: true }).count();
  const zoomIn = page.getByRole("button", { name: "Zoom in", exact: true });
  const reset = page.getByRole("button", { name: "Reset zoom" });
  const before = await playing();

  await zoomIn.click();
  await expect.poll(() => zoomOf(page)).toEqual({ a: 8, b: 8 });
  await reset.click();
  await expect.poll(() => zoomOf(page)).toEqual({ a: 12, b: 12 });
  expect(await playing()).toBe(before);

  await zoomIn.click();
  await reset.focus();
  await page.keyboard.press("Space");
  await expect.poll(() => zoomOf(page)).toEqual({ a: 12, b: 12 });
  await page.keyboard.press("Enter");
  expect(await playing()).toBe(before);
  await expect(lane(page, "A").getByTestId("player-detail")).toBeVisible();
});

test("A-GAIN is off at first, works per deck, and sets the gain to each loaded track's stored value", async ({ page }) => {
  const { a } = await twoPlayer(page, "", [3, 4]);
  const mixer = page.getByRole("group", { name: "Mixer" });
  const gainA = mixer.getByRole("slider", { name: "Deck A gain" });
  const gainB = mixer.getByRole("slider", { name: "Deck B gain" });
  const autoA = mixer.getByRole("button", { name: "Deck A A-GAIN" });
  await expect(autoA).toHaveAttribute("aria-pressed", "false");
  await expect(mixer.getByRole("button", { name: "Deck B A-GAIN" })).toHaveAttribute("aria-pressed", "false");
  await expect(gainA).toHaveAttribute("aria-valuetext", "0.0dB");

  // Turned on, it applies the loaded track's value at once, on its own deck only.
  // The mock stores -1 to -6 dB on each analysed track.
  await autoA.click();
  await expect(autoA).toHaveAttribute("aria-pressed", "true");
  await expect(gainA).toHaveAttribute("aria-valuetext", /^-[1-6]\.0dB$/);
  const first = await gainA.getAttribute("aria-valuetext");
  await expect(gainB).toHaveAttribute("aria-valuetext", "0.0dB");

  // Each load takes the new track's value; the neighbouring row's differs.
  const titles = page.locator('[role="gridcell"][data-col="title"]');
  await titles.nth(4).dblclick();
  await expect(a.getByTestId("player-title")).toContainText(await titles.nth(4).innerText());
  await expect(gainA).toHaveAttribute("aria-valuetext", /^-[1-6]\.0dB$/);
  await expect(gainA).not.toHaveAttribute("aria-valuetext", first ?? "");

  // Off, a load leaves the knob where it is.
  await autoA.click();
  await gainA.dblclick();
  await expect(gainA).toHaveAttribute("aria-valuetext", "0.0dB");
  await titles.nth(3).dblclick();
  await expect(a.getByTestId("player-title")).toContainText(await titles.nth(3).innerText());
  await expect(gainA).toHaveAttribute("aria-valuetext", "0.0dB");
});
