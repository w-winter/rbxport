/**
 * Restores the `pointerdown` WebKit leaves out of the first press after a drag
 * and drop.
 *
 * WebKit still holds the pointer pressed when a drag ends, so the next press
 * reaches the page as a `pointermove` and a `mousedown` with no `pointerdown`
 * [WebKit bug 202287]. A control that starts its press on `pointerdown` (an
 * EQ knob, the BPM circle, a track row's drag) ignored that press, and the
 * second one worked. Each `mousedown` that comes without its `pointerdown` is
 * given one here first, at the same element, so no control has to know.
 *
 * Only a press of the primary button alone is restored: a button pressed
 * while another is held is a `pointermove` and a `mousedown` by design.
 */

/** The id WebKit gives the mouse's pointer (`mousePointerID`). */
const MOUSE_POINTER_ID = 1;
const PRIMARY_BUTTON = 0;
/** `buttons` while the primary button is held and no other. */
const PRIMARY_ALONE = 1;

/** Watches `target`, the window in the app, for presses WebKit sent without a `pointerdown`. */
export function restorePointerDownAfterDrag(target: GlobalEventHandlers): void {
  // Set by a `pointerdown`, spent by the `mousedown` that follows it.
  let pointerDown = false;
  target.addEventListener("pointerdown", () => { pointerDown = true; }, true);
  target.addEventListener("mousedown", (event) => {
    const missing = !pointerDown && event.button === PRIMARY_BUTTON && event.buttons === PRIMARY_ALONE;
    pointerDown = false;
    if (!missing) return;
    // SAFETY: an event being dispatched always has its target.
    const pressed = event.target as EventTarget;
    pressed.dispatchEvent(new PointerEvent("pointerdown", {
      bubbles: true,
      cancelable: true,
      composed: true,
      view: event.view,
      screenX: event.screenX,
      screenY: event.screenY,
      clientX: event.clientX,
      clientY: event.clientY,
      ctrlKey: event.ctrlKey,
      shiftKey: event.shiftKey,
      altKey: event.altKey,
      metaKey: event.metaKey,
      button: event.button,
      buttons: event.buttons,
      pointerId: MOUSE_POINTER_ID,
      pointerType: "mouse",
      isPrimary: true,
    }));
    // The restored `pointerdown` set it; this press's `mousedown` is under way.
    pointerDown = false;
  }, true);
}
