/**
 * How much of the window the deck takes.
 *
 * rekordbox puts this in the top left corner, and it is a real layout switch
 * rather than a zoom: the browser is the same browser in every one of them,
 * and what changes is how many decks sit above it and how much of a deck each
 * of those shows.
 */
export type PlayerLayout = "one" | "two" | "simple" | "browser";

export const LAYOUTS: readonly { id: PlayerLayout; label: string }[] = [
  { id: "one", label: "1 PLAYER" },
  { id: "two", label: "2 PLAYER" },
  { id: "simple", label: "SIMPLE PLAYER" },
  { id: "browser", label: "FULL BROWSER" },
];

/** How many decks a layout draws. */
export function deckCount(layout: PlayerLayout): number {
  if (layout === "browser") return 0;
  if (layout === "two") return 2;
  return 1;
}

/**
 * Whether a layout draws the whole deck.
 *
 * The simple player is one strip: PLAY, the sleeve, the readouts over the
 * overview waveform, the rating — the parts you read a track with, without
 * the detail waveform, the transport rail and the cue list you set it up with.
 */
export function isFullDeck(layout: PlayerLayout): boolean {
  return layout !== "simple";
}

/** The label the dropdown shows, falling back rather than going blank. */
export function layoutLabel(layout: PlayerLayout): string {
  return LAYOUTS.find((entry) => entry.id === layout)?.label ?? "1 PLAYER";
}

/** Reads a stored or wire value back, so an unknown one cannot wedge the app. */
export function asLayout(value: unknown): PlayerLayout {
  return LAYOUTS.some((entry) => entry.id === value) ? (value as PlayerLayout) : "one";
}

/** A layout that draws a deck: where Toggle the layout goes back to from FULL BROWSER. */
export type DeckLayout = Exclude<PlayerLayout, "browser">;

/** A layout as a deck layout: FULL BROWSER, which has no deck, is 1 PLAYER. */
export function asDeckLayout(layout: PlayerLayout): DeckLayout {
  return layout === "browser" ? "one" : layout;
}

/**
 * Whether switching layouts puts deck B away, which pauses it.
 *
 * `from` is the layout whose decks are mounted: FULL BROWSER keeps the last
 * one's, hidden but running, so a move into it puts nothing away and a move
 * out of it is a move from those. Only a move from 2 PLAYER to 1 PLAYER or
 * SIMPLE PLAYER does: choosing 2 PLAYER again, or switching between layouts
 * that never drew deck B, leaves the transport alone.
 */
export function hidesSecondDeck(from: PlayerLayout, to: PlayerLayout): boolean {
  return from === "two" && to !== "browser" && deckCount(to) < 2;
}
