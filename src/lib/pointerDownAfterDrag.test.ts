/** @vitest-environment jsdom */
import { beforeAll, expect, it } from "vitest";
import { restorePointerDownAfterDrag } from "./pointerDownAfterDrag";

// jsdom has no PointerEvent; WebKit's carries these fields over MouseEvent's.
class TestPointerEvent extends MouseEvent {
  readonly pointerId: number;
  readonly pointerType: string;
  readonly isPrimary: boolean;
  constructor(type: string, init: PointerEventInit) {
    super(type, init);
    this.pointerId = init.pointerId ?? 0;
    this.pointerType = init.pointerType ?? "";
    this.isPrimary = init.isPrimary ?? false;
  }
}
beforeAll(() => {
  Object.defineProperty(globalThis, "PointerEvent", { configurable: true, value: TestPointerEvent });
});

/** A control under a fresh window stand-in, with every press event it receives. */
function control() {
  const host = document.createElement("div");
  const element = document.createElement("div");
  host.append(element);
  restorePointerDownAfterDrag(host);
  const seen: MouseEvent[] = [];
  element.addEventListener("pointerdown", event => seen.push(event));
  element.addEventListener("mousedown", event => seen.push(event));
  return { element, seen };
}

const press = (type: string, init: MouseEventInit = {}) =>
  new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, buttons: 1, ...init });

it("gives the first press after a drag the pointerdown WebKit left out, ahead of its mousedown", () => {
  const { element, seen } = control();
  // WebKit still holds the pointer pressed from the drag: a move, then the mousedown.
  element.dispatchEvent(press("pointermove"));
  element.dispatchEvent(press("mousedown", { clientX: 12, clientY: 34, shiftKey: true }));
  expect(seen.map(event => event.type)).toEqual(["pointerdown", "mousedown"]);
  const restored = seen[0];
  expect(restored).toBeInstanceOf(TestPointerEvent);
  expect(restored).toMatchObject({ clientX: 12, clientY: 34, button: 0, buttons: 1, shiftKey: true, pointerType: "mouse", isPrimary: true, bubbles: true });
});

it("leaves an ordinary press its one pointerdown, and gives a button pressed while another is held none", () => {
  const { element, seen } = control();
  element.dispatchEvent(press("pointerdown"));
  element.dispatchEvent(press("mousedown"));
  // The right button while the left is held: a move and a mousedown, by design.
  element.dispatchEvent(press("pointermove", { button: 2, buttons: 3 }));
  element.dispatchEvent(press("mousedown", { button: 2, buttons: 3 }));
  expect(seen.map(event => event.type)).toEqual(["pointerdown", "mousedown", "mousedown"]);
});

it("restores every such press, not only the first", () => {
  const { element, seen } = control();
  for (let drag = 0; drag < 2; drag += 1) {
    element.dispatchEvent(press("pointermove"));
    element.dispatchEvent(press("mousedown"));
  }
  expect(seen.map(event => event.type)).toEqual(["pointerdown", "mousedown", "pointerdown", "mousedown"]);
});
