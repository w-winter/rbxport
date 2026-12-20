/** @vitest-environment jsdom */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { runCommand } from "@/lib/commands";
import { DEFAULT_PREFERENCES } from "@/lib/preferences";
import { PreferencesProvider } from "@/store/usePreferences";
import { MixerStrip, type MixerStripProps } from "./MixerStrip";

declare global { var IS_REACT_ACT_ENVIRONMENT: boolean; }

const setChannelBand = vi.fn((_deck: string, _band: string, _position: number) => Promise.resolve());
const setChannelKill = vi.fn((_deck: string, _band: string, _killed: boolean) => Promise.resolve());
const setChannelTrim = vi.fn((_deck: string, _trim: number) => Promise.resolve());
const setChannelLevel = vi.fn((_deck: string, _level: number) => Promise.resolve());
const setCrossfade = vi.fn((_position: number) => Promise.resolve());
vi.mock("@/ipc/client", () => ({
  getBackend: () => Promise.resolve({ setChannelBand, setChannelKill, setChannelTrim, setChannelLevel, setCrossfade }),
}));

let host: HTMLDivElement;
let root: Root;

const EMPTY_DECKS: MixerStripProps["loaded"] = { a: { track: null, load: 0 }, b: { track: null, load: 0 } };

function render(overrides: Record<string, { key: string; shiftKey?: boolean }>, strip = true, props: Partial<MixerStripProps> = {}) {
  const preferences = { ...DEFAULT_PREFERENCES, keyboard: { ...DEFAULT_PREFERENCES.keyboard, overrides } };
  act(() => root.render(
    <PreferencesProvider value={{ preferences, update: vi.fn(), reset: vi.fn() }}>
      {strip ? <MixerStrip loaded={EMPTY_DECKS} {...props} /> : null}
    </PreferencesProvider>,
  ));
}

/** Mounts the strip and forgets the flat channel it sends on the way in. */
async function mount(overrides: Record<string, { key: string; shiftKey?: boolean }>) {
  render(overrides);
  await act(async () => {});
  for (const fn of [setChannelBand, setChannelKill, setChannelTrim, setChannelLevel, setCrossfade]) fn.mockClear();
}

beforeEach(() => {
  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  for (const fn of [setChannelBand, setChannelKill, setChannelTrim, setChannelLevel, setCrossfade]) fn.mockClear();
});
afterEach(() => { act(() => root.unmount()); host.remove(); });

const press = (init: KeyboardEventInit) =>
  act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, ...init })); });

it("toggles the assigned deck's band kill from the keyboard", async () => {
  await mount({ "a.eqKillLow": { key: "z" }, "b.eqKillHigh": { key: "u" } });
  press({ key: "z" });
  await act(async () => {});
  expect(setChannelKill).toHaveBeenCalledWith("a", "low", true);
  press({ key: "z" });
  await act(async () => {});
  expect(setChannelKill).toHaveBeenLastCalledWith("a", "low", false);
  press({ key: "u" });
  await act(async () => {});
  expect(setChannelKill).toHaveBeenLastCalledWith("b", "high", true);
});

it("does nothing while the kill keys are unbound", async () => {
  await mount({});
  press({ key: "z" });
  await act(async () => {});
  expect(setChannelKill).not.toHaveBeenCalled();
});

it("kills a band the same way from its command as from its key (#431)", async () => {
  await mount({ "b.eqKillMid": { key: "y" } });
  press({ key: "y" });
  await act(async () => {});
  expect(setChannelKill).toHaveBeenLastCalledWith("b", "mid", true);
  act(() => {
    expect(runCommand("eqKillMid", { scope: "b" })).toBe(true);
  });
  await act(async () => {});
  expect(setChannelKill).toHaveBeenLastCalledWith("b", "mid", false);
  // A held key's repeat is the same one press.
  act(() => {
    runCommand("eqKillMid", { scope: "b", repeat: true });
  });
  await act(async () => {});
  expect(setChannelKill).toHaveBeenCalledTimes(2);
});

/** What the engine was last told for each deck's bands and trim. */
function engine() {
  const kills = new Map<string, boolean>();
  for (const [deck, band, killed] of setChannelKill.mock.calls) kills.set(`${deck}.${band}`, killed);
  const trims = new Map<string, number>();
  for (const [deck, trim] of setChannelTrim.mock.calls) trims.set(deck, trim);
  const levels = new Map<string, number>();
  for (const [deck, level] of setChannelLevel.mock.calls) levels.set(deck, level);
  return { kills, trims, levels, crossfade: setCrossfade.mock.calls.at(-1)?.[0] };
}

it("leaves no band killed in the engine after 2 PLAYER, 1 PLAYER and back (#602)", async () => {
  // rekordbox 7.2.19 resets the 3 BAND EQ of both channels on every layout
  // change (`PlayCuePanel::notifyChangeLayoutExport` @0x100012b40 ->
  // `reset3BandEQ` @0x100012900) and draws the buttons from the engine.
  render({});
  await act(async () => {});
  // Deck A's comes first.
  const low = () => [...host.querySelectorAll<HTMLButtonElement>("button[aria-pressed]")].find((b) => b.textContent === "LOW");
  act(() => low()?.click());
  await act(async () => {});
  expect(low()?.getAttribute("aria-pressed")).toBe("true");
  expect(engine().kills.get("a.low")).toBe(true);

  // 1 PLAYER: no strip, and the deck that is left plays flat.
  render({}, false);
  await act(async () => {});
  expect(engine().kills.get("a.low")).toBe(false);
  expect(engine().trims.get("a")).toBe(1);
  expect(engine().crossfade).toBe(0.5);

  // Back to 2 PLAYER: the strip draws LOW unlit, and the engine agrees.
  setChannelKill.mockClear();
  render({});
  await act(async () => {});
  expect(low()?.getAttribute("aria-pressed")).toBe("false");
  for (const deck of ["a", "b"]) {
    for (const band of ["high", "mid", "low"]) expect(engine().kills.get(`${deck}.${band}`)).toBe(false);
  }
});

it("starts the engine flat with the strip, whatever an earlier strip left", async () => {
  render({});
  await act(async () => {});
  expect(setChannelKill).toHaveBeenCalledTimes(6);
  expect(setChannelKill.mock.calls.every(([, , killed]) => killed === false)).toBe(true);
  expect(setChannelTrim).toHaveBeenCalledWith("a", 1);
  expect(setChannelTrim).toHaveBeenCalledWith("b", 1);
  expect(setChannelLevel).toHaveBeenCalledWith("a", 1);
  expect(setChannelLevel).toHaveBeenCalledWith("b", 1);
});


it("reports rounded crossfader endpoints, the delay, a second move and teardown", () => {
  vi.useFakeTimers();
  const onOffAirChange = vi.fn();
  try {
    render({}, true, { onOffAirChange });
    const slider = host.querySelector<HTMLElement>('[aria-label="Crossfader"]')!;
    Object.defineProperty(slider, "setPointerCapture", { value: vi.fn(), configurable: true });
    // The fader runs across: 1,023 pixels of travel, A at the left.
    Object.defineProperty(slider, "getBoundingClientRect", { value: () => new DOMRect(0, 0, 1_023, 10) });
    const move = (step: number) => act(() => {
      slider.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, clientX: step }));
    });

    move(4);
    act(() => { vi.advanceTimersByTime(300); });
    expect(onOffAirChange).toHaveBeenLastCalledWith(null);
    move(3);
    act(() => { vi.advanceTimersByTime(299); });
    expect(onOffAirChange).toHaveBeenLastCalledWith(null);
    act(() => { vi.advanceTimersByTime(1); });
    expect(onOffAirChange).toHaveBeenLastCalledWith("b");
    move(1019);
    expect(onOffAirChange).toHaveBeenLastCalledWith(null);
    move(1020);
    expect(onOffAirChange).toHaveBeenLastCalledWith(null);
    move(1021);
    expect(onOffAirChange).toHaveBeenLastCalledWith("a");
    move(512);
    move(1020);
    move(512);
    act(() => { vi.advanceTimersByTime(300); });
    expect(onOffAirChange).toHaveBeenLastCalledWith(null);
    move(1020);
    render({}, false);
    act(() => { vi.advanceTimersByTime(300); });
    expect(onOffAirChange).toHaveBeenLastCalledWith(null);
  } finally {
    vi.useRealTimers();
  }
});

it("reports hard trim mute and clears it when the strip goes away", async () => {
  const onChannelMute = vi.fn();
  render({}, true, { onChannelMute });
  const knob = host.querySelector<HTMLElement>('[aria-label="Deck A gain"]')!;
  Object.defineProperty(knob, "setPointerCapture", { value: vi.fn(), configurable: true });
  await act(() => {
    knob.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, clientY: 0 }));
    knob.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, clientY: 120 }));
    return Promise.resolve();
  });
  expect(setChannelTrim).toHaveBeenCalledWith("a", 0);
  expect(onChannelMute).toHaveBeenCalledWith("a", true);
  onChannelMute.mockClear();
  render({}, false);
  expect(onChannelMute).toHaveBeenCalledWith("a", false);
});

it("silences a deck with its channel fader at the bottom, reports it muted, and puts it back up with the strip gone", async () => {
  const onChannelMute = vi.fn();
  render({}, true, { onChannelMute });
  await act(async () => {});
  const fader = host.querySelector<HTMLElement>('[aria-label="Deck B channel fader"]')!;
  Object.defineProperty(fader, "setPointerCapture", { value: vi.fn() });
  // 60 pixels of throw, the top of it at 0.
  Object.defineProperty(fader, "getBoundingClientRect", { value: () => new DOMRect(0, 0, 36, 60) });
  const press = (clientY: number) => act(() => {
    fader.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, clientY }));
  });

  press(15);
  await act(async () => {});
  expect(engine().levels.get("b")).toBe(0.75);
  expect(onChannelMute).toHaveBeenLastCalledWith("b", false);
  // Past the bottom is the bottom: silent, and off air.
  press(80);
  await act(async () => {});
  expect(engine().levels.get("b")).toBe(0);
  expect(onChannelMute).toHaveBeenLastCalledWith("b", true);

  // 1 PLAYER has no fader to raise it with, so the deck goes back to full.
  render({}, false);
  await act(async () => {});
  expect(engine().levels.get("b")).toBe(1);
  expect(onChannelMute).toHaveBeenLastCalledWith("b", false);
});

it("adjusts individual EQ bands and returns them to unity on reset and layout change", async () => {
  await mount({});
  for (const deck of ["a", "b"]) {
    for (const band of ["low", "mid", "high"]) {
      const label = `Deck ${deck.toUpperCase()} ${band} EQ`;
      const knob = host.querySelector<HTMLElement>(`[aria-label="${label}"]`)!;
      Object.defineProperty(knob, "setPointerCapture", { value: vi.fn() });
      act(() => {
        knob.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, clientY: 60 }));
        knob.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, clientY: 30 }));
        knob.dispatchEvent(new MouseEvent("lostpointercapture", { bubbles: true }));
      });
      await act(async () => {});
      expect(setChannelBand).toHaveBeenLastCalledWith(deck, band, 0.75);
      act(() => { knob.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); });
      await act(async () => {});
      expect(setChannelBand).toHaveBeenLastCalledWith(deck, band, 0.5);
    }
  }
  setChannelBand.mockClear();
  render({}, false);
  await act(async () => {});
  expect(setChannelBand).toHaveBeenCalledWith("b", "high", 0.5);
});
