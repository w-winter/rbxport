/**
 * What a deck draws in the 2 PLAYER layout and nowhere else.
 *
 * The layout follows rekordbox's two-deck horizontal arrangement, a CDJ, a
 * mixer and a CDJ side by side: both detail waveforms run the window's width
 * above the decks (the shell draws that band), and under it each deck is a
 * title row, its overview and phrase bar, and a control area. The control
 * area reads Q, MT, CUE and PLAY down one column, then the BPM circle or the
 * tempo slider in its place, the same way on both decks as on two CDJs, with
 * the loop controls and the pad panel on the deck's outer side: deck 1's on
 * its left, deck 2's on its right.
 *
 * `Player` still owns the deck: the engine, the cues, the frame loop and the
 * keys. These are the pieces it draws when it is told `dual`, given the values
 * and the controls it already holds.
 */
import { memo, useRef, useState, type CSSProperties, type MouseEvent, type ReactNode, type Ref } from "react";

import type { Cue, DeckId, RowDto } from "@/ipc/types";
import { LoopInIcon, LoopOutIcon, MagnifierMinusIcon, MagnifierPlusIcon } from "@/components/icons";
import {
  faderToTempo, LOOP_BEATS_MAX, LOOP_BEATS_MIN, loopBeatsLabel, nextTempoRange, tempoRangeLabel, tempoToFader, type TempoRange,
} from "@/lib/player";
import styles from "./DualDeck.module.css";
import { TimeReadouts, type PositionSource } from "./TimeReadouts";
import type { HotCueActions } from "./useHotCues";
import { useTooltip } from "@/store/usePreferences";

export interface DualHeadProps {
  deck: DeckId;
  track: RowDto | null;
  positionSource: PositionSource;
  total: number;
  /** The sleeve button, which `Player` builds because it owns load and eject. */
  sleeve: ReactNode;
  /** The track's own BPM, printed; the playing BPM, which a double click edits, is the circle's. */
  bpm: string;
  keyControl: ReactNode;
  /**
   * BEAT SYNC: pull this deck to the master. The master's own can be lit as
   * well, as in rekordbox, so it follows when the other deck takes MASTER.
   */
  onBeatSync: () => void;
  /** BEAT SYNC is lit. */
  synced: boolean;
  isMaster: boolean;
  onMaster: (() => void) | undefined;
}

/**
 * The title row: the deck's number, the sleeve, the title over the artist,
 * the BPM and the times, and at the right two rows of controls, KEY SYNC and
 * BEAT SYNC over the key shift and MASTER. As in rekordbox, the title has its
 * line to itself and the readouts share the artist's, so a narrow deck cuts
 * the artist short before the title.
 */
export const DualHead = memo(function DualHead({
  deck, track, positionSource, total, sleeve, bpm, keyControl, onBeatSync, synced, isMaster, onMaster,
}: DualHeadProps) {
  const tip = useTooltip();
  return (
    <div className={styles.head} data-testid="player-head-row">
      <span className={styles.deckNumber} aria-hidden>{deck === "a" ? "1" : "2"}</span>
      {sleeve}
      <div className={styles.text}>
        <span className={styles.title} data-testid="player-title">
          {track ? track.title : ""}
        </span>
        <div className={styles.subline}>
          <span className={styles.artist} data-testid="player-artist">
            {track ? track.artist : ""}
          </span>
          {track ? (
            <div className={styles.readouts}>
              <span data-testid="player-track-bpm">{bpm}</span>
              <TimeReadouts source={positionSource} total={total} classes={styles} />
            </div>
          ) : null}
        </div>
      </div>
      <div className={styles.right}>
        {/* KEY SYNC shifts the key to the master's — "Enable/Disable Key
            Sync." in german.lang. It is drawn and inert, with the reason. */}
        <button
          type="button"
          className={styles.syncButton}
          aria-label="Key sync"
          disabled
          title={tip("Key sync needs a key shifter, which the engine does not have yet.")}
        >
          KEY SYNC
        </button>
        <button
          type="button"
          className={styles.syncButton}
          aria-label="Beat sync"
          aria-pressed={synced}
          data-on={synced ? "" : undefined}
          disabled={!track}
          title={tip(
            isMaster
              ? "This deck is the master; sync the other one to it."
              : synced
                ? "Following the master's tempo; press to stop."
                : "Match this deck to the master's tempo and bar, and keep its tempo.",
          )}
          onClick={onBeatSync}
        >
          BEAT SYNC
        </button>
        <div className={styles.keyCell}>{keyControl}</div>
        <button
          type="button"
          className={styles.masterButton}
          aria-label="Sync master"
          aria-pressed={isMaster}
          data-on={isMaster ? "" : undefined}
          onClick={onMaster}
        >
          MASTER
        </button>
      </div>
    </div>
  );
});

/** The control area's parts, placed by deck: see the module comment. */
export interface DualControlAreaProps {
  deck: DeckId;
  /** The pad panel: `DualPadPanel`. */
  pads: ReactNode;
  /** The loop and beat jump controls: `DualLoopCluster`. */
  loop: ReactNode;
  /** Q, MT, CUE and PLAY, top to bottom. */
  transport: ReactNode;
  /** `JogDisplay`, or `DualTempoSlider` while Display Tempo slider is on: both take the same width. */
  tempo: ReactNode;
}

export function DualControlArea({ deck, pads, loop, transport, tempo }: DualControlAreaProps) {
  return (
    <div className={styles.controlArea} data-deck={deck} data-testid="player-controls">
      <div className={styles.padsArea}>{pads}</div>
      <div className={styles.loopArea}>{loop}</div>
      <div className={styles.transportArea} role="group" aria-label={deck === "b" ? "Deck B transport" : "Deck A transport"}>
        {transport}
      </div>
      <div className={styles.tempoArea}>{tempo}</div>
    </div>
  );
}

/** What the pad panel shows: the hot cue pads, the memory cue list, the grid editor or the track's information. */
export type PadView = "hotCue" | "memory" | "grid" | "info";

const PAD_VIEWS: readonly { id: PadView; label: string }[] = [
  { id: "hotCue", label: "HOT CUE" },
  { id: "memory", label: "MEMORY" },
  { id: "grid", label: "GRID" },
  { id: "info", label: "INFO" },
];

/** The pad panel: the chosen view, with the switch between views under it. */
export function DualPadPanel({ view, onView, children }: { view: PadView; onView: (view: PadView) => void; children: ReactNode }) {
  return (
    <div className={styles.padPanel}>
      <div className={styles.padBody} data-view={view}>{children}</div>
      <div className={styles.padTabs} role="tablist" aria-label="Pad panel">
        {PAD_VIEWS.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={view === tab.id}
            className={styles.padTab}
            data-on={view === tab.id || undefined}
            onClick={() => onView(tab.id)}
          >
            {tab.label}
          </button>
        ))}
      </div>
    </div>
  );
}

/**
 * The HOT CUE view: the pads in two columns, A to D down the first and E to
 * H down the second, as rekordbox lays them out, each with its cue's name.
 * A set pad calls its cue and an empty one sets it at the playhead, as the
 * one-deck pads do; ✕ clears a set pad, a right-click picks its colour, and
 * dragging it onto another pad moves the cue there, as the cue list does.
 */
export function DualHotCuePads({ letters, hot, styleOf, nameOf, editReason, onColourMenu }: {
  letters: readonly string[];
  hot: HotCueActions;
  /** The pad's colour, as `cueStyle` gives it. */
  styleOf: (cue: Cue | null) => CSSProperties;
  /** The cue's name, renamed in place on a double click. */
  nameOf: (cue: Cue) => ReactNode;
  /** Why an empty pad cannot be set, when it cannot. */
  editReason: string | undefined;
  onColourMenu: (event: MouseEvent, cue: Cue) => void;
}) {
  const tip = useTooltip();
  /** The pad being dragged, and the pad it is over. */
  const [dragSlot, setDragSlot] = useState<string | null>(null);
  const [dropSlot, setDropSlot] = useState<string | null>(null);
  const endDrag = () => {
    setDragSlot(null);
    setDropSlot(null);
  };
  return (
    <div className={styles.hotPads} aria-label="Hot cues">
      {letters.map((letter) => {
        const cue = hot.at(letter);
        return (
          <HotPad
            key={letter}
            letter={letter}
            cue={cue}
            hot={hot}
            style={styleOf(cue)}
            name={cue ? nameOf(cue) : null}
            emptyTitle={tip(editReason ?? `Set Hot Cue ${letter}`)}
            onColourMenu={onColourMenu}
            drag={{
              dragging: dragSlot === letter,
              target: dragSlot !== null && dragSlot !== letter && dropSlot === letter,
              active: dragSlot !== null,
              start: () => setDragSlot(letter),
              end: endDrag,
              over: () => setDropSlot(letter),
              leave: () => setDropSlot((over) => (over === letter ? null : over)),
              drop: () => {
                if (dragSlot !== null) hot.move(dragSlot, letter);
                endDrag();
              },
            }}
          />
        );
      })}
    </div>
  );
}

/** A pad's part in a drag between pads, which `DualHotCuePads` holds. */
interface PadDrag {
  /** This pad is the one being dragged. */
  dragging: boolean;
  /** Another pad is being dragged over this one. */
  target: boolean;
  /** Some pad is being dragged. */
  active: boolean;
  start: () => void;
  end: () => void;
  over: () => void;
  leave: () => void;
  drop: () => void;
}

/** One pad: its letter, its cue's name, and ✕ while it holds a cue that can be cleared. */
function HotPad({ letter, cue, hot, style, name, emptyTitle, drag, onColourMenu }: {
  letter: string;
  cue: Cue | null;
  hot: HotCueActions;
  style: CSSProperties;
  name: ReactNode;
  emptyTitle: string | undefined;
  drag: PadDrag;
  onColourMenu: (event: MouseEvent, cue: Cue) => void;
}) {
  const live = cue !== null || hot.canEdit;
  const editable = cue !== null && hot.canEdit && cue.id !== "";
  const press = () => hot.press(letter);
  return (
    <div
      role="button"
      tabIndex={live ? 0 : -1}
      className={styles.hotPad}
      aria-label={`Hot cue ${letter}`}
      aria-disabled={live ? undefined : true}
      data-set={cue ? "" : undefined}
      data-dragging={drag.dragging ? "" : undefined}
      data-drop={drag.target ? "" : undefined}
      style={style}
      title={cue ? undefined : emptyTitle}
      draggable={editable}
      onDragStart={(event) => {
        if (!editable) return;
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", `hot-cue:${letter}`);
        drag.start();
      }}
      onDragEnd={drag.end}
      onDragOver={(event) => {
        if (!drag.active) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        drag.over();
      }}
      onDragLeave={drag.leave}
      onDrop={(event) => {
        if (!drag.active) return;
        event.preventDefault();
        drag.drop();
      }}
      onClick={live ? press : undefined}
      onContextMenu={(event) => {
        // Over an empty pad, or a read-only library, the browser's own menu.
        if (cue === null || !hot.canEdit) return;
        event.preventDefault();
        event.stopPropagation();
        onColourMenu(event, cue);
      }}
      onKeyDown={(event) => {
        if (event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        press();
      }}
    >
      <span className={styles.hotLetter}>{letter}</span>
      {name}
      {editable ? <PadClear letter={letter} onClear={() => hot.clear(letter)} /> : null}
    </div>
  );
}

/** A pad's ✕, shown over a set pad while the pointer is on it. */
function PadClear({ letter, onClear }: { letter: string; onClear: () => void }) {
  const tip = useTooltip();
  return (
    <button
      type="button"
      className={styles.hotClear}
      aria-label={`Clear hot cue ${letter}`}
      title={tip(`Clear Hot Cue ${letter}`)}
      onClick={(event) => {
        // The pad underneath calls the cue; a clear is not also a jump.
        event.stopPropagation();
        onClear();
      }}
    >
      ✕
    </button>
  );
}

/**
 * Q over MT, at the top of the column CUE and PLAY finish. MT is here with
 * the tempo slider showing as well: the 2 PLAYER slider has no MASTER TEMPO.
 */
export function DualDeckButtons({ quantize, onQuantize, masterTempo }: {
  quantize: boolean;
  onQuantize: () => void;
  masterTempo: { on: boolean; disabled: boolean; onToggle: () => void };
}) {
  return (
    <>
      <button
        type="button"
        className={styles.chip}
        aria-label="Quantize"
        aria-pressed={quantize}
        data-on={quantize ? "" : undefined}
        onClick={onQuantize}
      >
        Q
      </button>
      <button
        type="button"
        className={styles.chip}
        aria-label="Master tempo"
        aria-pressed={masterTempo.on}
        data-on={masterTempo.on ? "" : undefined}
        disabled={masterTempo.disabled}
        onClick={masterTempo.onToggle}
      >
        MT
      </button>
    </>
  );
}

/** How far a CDJ's platter turns in a second at 33⅓ rpm: one turn every 1.8 s. */
export const JOG_DEGREES_PER_SECOND = 200;

/** How far a drag on the circle moves the tempo from one end of its range to the other. */
const JOG_DRAG_TRAVEL_PX = 120;
/** How far a press moves before it is a drag, so a click or a double click never moves the tempo. */
const JOG_DRAG_START_PX = 3;

/** The tempo as the circle prints it: "0.00%", or signed to the hundredth of a percent. */
function tempoPercent(tempo: number): string {
  const hundredths = Math.round((tempo - 1) * 10_000);
  if (hundredths === 0) return "0.00%";
  return `${hundredths > 0 ? "+" : "-"}${(Math.abs(hundredths) / 100).toFixed(2)}%`;
}

/** The tempo %, which a double click sets back to 0%, and so the BPM back to the track's own. */
export function TempoPercent({ tempo, onReset }: { tempo: number; onReset: () => void }) {
  const tip = useTooltip();
  return (
    <span className={styles.percent} data-testid="player-tempo-percent"
      title={tip("Double-click to reset the tempo to 0%")} onDoubleClick={onReset}>
      {tempoPercent(tempo)}
    </span>
  );
}

export interface JogDisplayProps {
  /** The playing BPM, which a double click edits: `BpmReadout`. */
  bpm: ReactNode;
  /** `TempoPercent`. */
  percent: ReactNode;
  tempo: number;
  range: TempoRange;
  onRange: (range: TempoRange) => void;
  playing: boolean;
  /** The ring the frame loop turns with the track's position. */
  marker: Ref<HTMLSpanElement>;
  /** Takes the tempo a drag on the circle sets; null while the tempo is not the deck's to set. */
  onDrag: ((tempo: number) => void) | null;
}

/**
 * The BPM circle, after rekordbox's jog display: the playing BPM over the
 * tempo % and the range, inside a ring whose red marker turns with the
 * track. A vertical drag on it moves the tempo through the range without
 * showing a fader: up raises the BPM, as the number it moves reads, rather
 * than the other way round as a CDJ's tempo fader does.
 *
 * The pointer is captured only once a press has moved past
 * `JOG_DRAG_START_PX`, so a double click still reaches the BPM and the %.
 */
export function JogDisplay({ bpm, percent, tempo, range, onRange, playing, marker, onDrag }: JogDisplayProps) {
  const tip = useTooltip();
  /** The press that may become a drag: where it began, and the fader position then. */
  const press = useRef<{ y: number; at: number } | null>(null);
  return (
    <div
      className={styles.jog}
      role="group"
      aria-label="Tempo"
      data-playing={playing || undefined}
      data-draggable={onDrag ? "" : undefined}
      onPointerDown={(event) => {
        if (onDrag === null || event.button !== 0 || event.target instanceof HTMLInputElement) return;
        press.current = { y: event.clientY, at: tempoToFader(tempo, range) };
      }}
      onPointerMove={(event) => {
        const held = press.current;
        if (held === null || onDrag === null) return;
        if ((event.buttons & 1) === 0) {
          press.current = null;
          return;
        }
        const travel = event.clientY - held.y;
        if (!event.currentTarget.hasPointerCapture(event.pointerId)) {
          if (Math.abs(travel) < JOG_DRAG_START_PX) return;
          event.currentTarget.setPointerCapture(event.pointerId);
        }
        onDrag(faderToTempo(held.at - (travel / JOG_DRAG_TRAVEL_PX) * 2, range));
      }}
      onPointerUp={() => { press.current = null; }}
      onPointerCancel={() => { press.current = null; }}
    >
      <span ref={marker} className={styles.jogTurn} aria-hidden>
        <span className={styles.jogRing} />
        <span className={styles.jogMarker} />
      </span>
      <div className={styles.jogFace}>
        <span className={styles.jogBpm}>{bpm}</span>
        <span className={styles.jogTempo}>
          {percent}
          <button type="button" className={styles.jogRange} aria-label="Tempo range"
            title={tip("Change the tempo range")} onClick={() => onRange(nextTempoRange(range))}>
            {tempoRangeLabel(range)}
          </button>
        </span>
      </div>
    </div>
  );
}

/** The tempo slider in the circle's place, with the playing BPM and the tempo % over it. */
export function DualTempoSlider({ bpm, percent, slider }: { bpm: ReactNode; percent: ReactNode; slider: ReactNode }) {
  return (
    <div className={styles.tempoColumn}>
      <div className={styles.tempoHead}>
        <span className={styles.tempoHeadBpm}>{bpm}</span>
        {percent}
      </div>
      {slider}
    </div>
  );
}

export interface DualLoop {
  /** AU: a beat loop of `beats` from the head. MA: IN and OUT by hand. */
  mode: "auto" | "manual";
  onMode: (mode: "auto" | "manual") => void;
  /** The beat loop length, LOOP_BEATS_MIN to LOOP_BEATS_MAX beats. */
  beats: number;
  onShorter: () => void;
  onLonger: () => void;
  /** A loop is playing. */
  active: boolean;
  /**
   * The playing loop is the beat loop the field set, which lights the
   * field. A memory, hot or manual loop plays with the field unlit.
   */
  beatLoopOn: boolean;
  /** MA: an IN is set and waits for its OUT. */
  pendingIn: boolean;
  /** A track with a grid to count beats on. */
  canLoop: boolean;
  /** No track to loop. */
  idle: boolean;
  /** A loop range exists, playing or not. */
  hasLoop: boolean;
  /**
   * The length field: start a beat loop, exit the one it lit, or turn a
   * memory, hot or manual loop that plays into a beat loop of its length.
   */
  onToggle: () => void;
  onIn: () => void;
  onOut: () => void;
}

/**
 * The loop length with a step either side, AU | MA, IN and OUT, and under
 * them the beat jump: `Player`'s own jump buttons and size menu.
 */
export const DualLoopCluster = memo(function DualLoopCluster({ loop, jumps, jumpSize }: {
  loop: DualLoop;
  jumps: ReactNode;
  jumpSize: ReactNode;
}) {
  const tip = useTooltip();
  return (
    <div className={styles.loopCluster}>
      {/* The beat loop length — "Switch the page of beat length" in
          german.lang. The field starts a loop of that length, or exits the
          beat loop it lit; a memory, hot or manual loop that plays becomes
          a loop of that length from its in point. A step changes the length
          of a playing loop. */}
      <div className={styles.loopLength} role="group" aria-label="Beat loop length">
        <button type="button" className={styles.step} aria-label="Shorter loop" disabled={loop.beats <= LOOP_BEATS_MIN} onClick={loop.onShorter}>‹</button>
        <button
          type="button"
          className={styles.loopField}
          data-on={loop.beatLoopOn || undefined}
          aria-pressed={loop.beatLoopOn}
          aria-label={loop.beatLoopOn ? "Exit loop" : `${loop.beats} beat loop`}
          title={tip(loop.beatLoopOn ? "Exit the loop" : `${loopBeatsLabel(loop.beats)} Beat Loop`)}
          disabled={!loop.canLoop}
          onClick={loop.onToggle}
        >
          {loopBeatsLabel(loop.beats)}
        </button>
        <button type="button" className={styles.step} aria-label="Longer loop" disabled={loop.beats >= LOOP_BEATS_MAX} onClick={loop.onLonger}>›</button>
      </div>

      {/* AU | MA: "Change Auto Beat Loop/Manual Loop display" in german.lang. */}
      <div className={styles.pair} role="group" aria-label="Loop mode">
        <button
          type="button"
          className={styles.chip}
          data-on={loop.mode === "auto" || undefined}
          aria-pressed={loop.mode === "auto"}
          title={tip("Auto Beat Loop")}
          onClick={() => loop.onMode("auto")}
        >
          AU
        </button>
        <button
          type="button"
          className={styles.chip}
          data-on={loop.mode === "manual" || undefined}
          aria-pressed={loop.mode === "manual"}
          title={tip("Manual Loop")}
          onClick={() => loop.onMode("manual")}
        >
          MA
        </button>
      </div>

      {/* Loop In and Loop Out — german.lang's names. In AU, IN starts a beat
          loop of the length above; in MA, IN and OUT set its ends. OUT with
          no IN waiting is RELOOP/EXIT. */}
      <div className={styles.pair} role="group" aria-label="Loop">
        <button
          type="button"
          className={styles.icon}
          aria-label="Loop in"
          data-on={loop.active || loop.pendingIn || undefined}
          disabled={loop.mode === "auto" ? !loop.canLoop : loop.idle}
          title={tip(loop.mode === "auto" ? `${loopBeatsLabel(loop.beats)} Beat Loop` : "Loop In")}
          onClick={loop.onIn}
        >
          <LoopInIcon className={styles.loopGlyph} />
        </button>
        <button
          type="button"
          className={styles.icon}
          aria-label="Loop out"
          data-on={loop.active || undefined}
          disabled={!loop.pendingIn && !loop.hasLoop}
          title={tip(loop.pendingIn ? "Loop Out" : "Reloop/Exit")}
          onClick={loop.onOut}
        >
          <LoopOutIcon className={styles.loopGlyph} />
        </button>
      </div>

      <div className={`${styles.pair} ${styles.jump}`} role="group" aria-label="Beat jump">{jumps}</div>
      <div className={styles.jumpSize}>{jumpSize}</div>
    </div>
  );
});

/**
 * The zoom cluster the pair shares: + over RST over −, at the left of the
 * two detail waveforms. Pressing it zooms both.
 *
 * RST is "Reset the zoom ratio" (rekordbox 7.2.18 manual p.75), and it resets
 * both: `djplay::WaveViewArea::buttonClicked` @0x100c95708 calls
 * `PlayerWaveView::zoomReset` @0x100c91390 on deck A's view and on deck B's.
 */
export function DualZoom({ onZoom, onReset }: { onZoom: (by: number) => void; onReset: () => void }) {
  const tip = useTooltip();
  return (
    <div className={styles.zoom} role="group" aria-label="Waveform zoom" data-own-activation="">
      <button type="button" className={styles.zoomButton} aria-label="Zoom in" onClick={() => onZoom(-1)}>
        <MagnifierPlusIcon className={styles.zoomGlyph} />
      </button>
      <button type="button" className={styles.zoomReset} aria-label="Reset zoom" title={tip("Reset the zoom ratio")} onClick={onReset}>
        RST
      </button>
      <button type="button" className={styles.zoomButton} aria-label="Zoom out" onClick={() => onZoom(1)}>
        <MagnifierMinusIcon className={styles.zoomGlyph} />
      </button>
    </div>
  );
}
