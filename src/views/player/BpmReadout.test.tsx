/** @vitest-environment jsdom */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { BpmReadout } from "./BpmReadout";

declare global { var IS_REACT_ACT_ENVIRONMENT: boolean; }

let host: HTMLDivElement;
let root: Root;
const changed = vi.fn();

beforeEach(() => {
  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  changed.mockClear();
  act(() => root.render(<BpmReadout bpmX100={12800} baseBpmX100={12800} onBpmChange={changed} />));
});
afterEach(() => { act(() => root.unmount()); host.remove(); });

it("edits playback BPM on a double click", () => {
  const readout = host.querySelector('[data-testid="player-bpm"]')!;
  act(() => { readout.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); });
  const input = host.querySelector("input")!;
  expect(input.value).toBe("128.00");
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "130.50");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  act(() => { input.dispatchEvent(new FocusEvent("focusout", { bubbles: true })); });
  expect(changed).toHaveBeenCalledWith(130.5);
});

it("ignores an invalid tempo", () => {
  act(() => { host.querySelector('[data-testid="player-bpm"]')!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); });
  const input = host.querySelector("input")!;
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "300");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  act(() => { input.dispatchEvent(new FocusEvent("focusout", { bubbles: true })); });
  expect(changed).not.toHaveBeenCalled();
});
