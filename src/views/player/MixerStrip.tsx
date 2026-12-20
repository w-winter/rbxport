import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { DeckId, EqBand } from "@/ipc/types";
import { getBackend } from "@/ipc/client";
import { crossfaderAirReporter } from "@/lib/syncMaster";
import { keyMap } from "@/lib/keyPresets";
import { detectPlatform, dispatchBinding, eqKillBand } from "@/lib/shortcuts";
import { runCommand, type CommandInput } from "@/lib/commands";
import { useCommands } from "@/store/useCommands";
import { usePreferencesContext } from "@/store/usePreferences";
import styles from "./MixerStrip.module.css";

/** High to low, as the strip is drawn and as the mixer names them. */
const BANDS: ReadonlyArray<{ id: EqBand; label: string }> = [
  { id: "high", label: "HIGH" },
  { id: "mid", label: "MID" },
  { id: "low", label: "LOW" },
];

/** The knob's travel in pixels: a full sweep is this far under the pointer. */
const KNOB_TRAVEL = 120;
const EQ_UNITY = 0.5;
/** The trim's top, +6 dB; the engine clamps to it too. */
const TRIM_MAX = 2;

/**
 * What a deck holds, for A-GAIN: its library track, or null when it is empty
 * or holds a file from outside the library, and a count that rises with
 * every load, the same track loaded again included.
 */
export interface DeckLoad {
  track: string | null;
  load: number;
}

/**
 * How close to the middle the crossfader snaps.
 *
 * The centre is a position people aim for and cannot hit by hand on a short
 * fader, so it is a detent — three pixels of it, which is under a millimetre.
 */
const DETENT = 3;

/** How far an arrow key moves a channel fader: twenty presses end to end. */
const FADER_KEY_STEP = 0.05;

/**
 * Puts a deck's channel back to flat in the engine: unity trim, no band
 * killed, the channel fader up.
 *
 * The strip holds what it draws, and the engine outlives it, so the two only
 * agree if the strip says so whenever it comes or goes. rekordbox 7.2.19 does
 * the same on a layout change: `djplay::PlayCuePanel::notifyChangeLayoutExport`
 * @0x100012b40 calls `reset3BandEQ` @0x100012900, which sets all three bands
 * of both channels back to centre in the engine and redraws the buttons from
 * it (#602). Leaving a kill behind played the band cut after a trip through
 * 1 PLAYER, under a strip that drew it unlit.
 */
function flatten(deck: DeckId) {
  void (async () => {
    const backend = await getBackend();
    await Promise.all([
      backend.setChannelTrim(deck, 1),
      backend.setChannelLevel(deck, 1),
      ...BANDS.map((band) => backend.setChannelBand(deck, band.id, EQ_UNITY)),
      ...BANDS.map((band) => backend.setChannelKill(deck, band.id, false)),
    ]);
  })().catch(() => {});
}

/** Trim as a dB reading, which is what the strip prints above the knob. */
function trimLabel(trim: number): string {
  if (trim <= 0) return "-∞dB";
  const db = 20 * Math.log10(trim);
  return `${db > 0 ? "+" : ""}${db.toFixed(1)}dB`;
}

function Knob({ label, value, max, text, onChange }: {
  label: string;
  value: number;
  max: number;
  text: string;
  onChange: (value: number) => void;
}) {
  const drag = useRef<{ y: number; from: number } | null>(null);
  const change = (next: number) => onChange(Math.min(Math.max(next, 0), max));
  return (
    <div
      className={styles.knob}
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-orientation="vertical"
      aria-valuemin={0}
      aria-valuemax={max}
      aria-valuenow={Number(value.toFixed(3))}
      aria-valuetext={text}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { y: event.clientY, from: value };
      }}
      onPointerMove={(event) => {
        const start = drag.current;
        if (start) change(start.from + (start.y - event.clientY) / KNOB_TRAVEL * max);
      }}
      onLostPointerCapture={() => { drag.current = null; }}
      onDoubleClick={() => onChange(max / 2)}
      onKeyDown={(event) => {
        const step = max / 40;
        if (event.key === "ArrowUp") change(value + step);
        else if (event.key === "ArrowDown") change(value - step);
        else return;
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      <span className={styles.tick} style={{ rotate: `${value / max * 300 - 150}deg` }} aria-hidden />
    </div>
  );
}

function EqKnob({ deck, band }: { deck: DeckId; band: EqBand }) {
  const [position, setPosition] = useState(EQ_UNITY);
  return (
    <Knob
      label={`Deck ${deck.toUpperCase()} ${band} EQ`}
      value={position}
      max={1}
      text={position === EQ_UNITY ? "Flat" : `${Math.round(position * 100)}%`}
      onChange={(next) => {
        setPosition(next);
        void getBackend().then(backend => backend.setChannelBand(deck, band, next)).catch(() => {});
      }}
    />
  );
}

/**
 * A channel fader: the level at the top, silence at the bottom. A press
 * anywhere on it takes the handle there, as the crossfader's does.
 */
function ChannelFader({ deck, level, onChange }: { deck: DeckId; level: number; onChange: (level: number) => void }) {
  const track = useRef<HTMLDivElement>(null);
  const move = (clientY: number) => {
    const box = track.current?.getBoundingClientRect();
    if (!box || box.height === 0) return;
    onChange(Math.min(Math.max(1 - (clientY - box.top) / box.height, 0), 1));
  };
  return (
    <div
      ref={track}
      className={styles.channelFader}
      role="slider"
      tabIndex={0}
      aria-label={`Deck ${deck.toUpperCase()} channel fader`}
      aria-orientation="vertical"
      aria-valuemin={0}
      aria-valuemax={1}
      aria-valuenow={Number(level.toFixed(2))}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        move(event.clientY);
      }}
      onPointerMove={(event) => {
        if (event.buttons !== 0) move(event.clientY);
      }}
      onKeyDown={(event) => {
        if (event.key === "ArrowUp") onChange(Math.min(level + FADER_KEY_STEP, 1));
        else if (event.key === "ArrowDown") onChange(Math.max(level - FADER_KEY_STEP, 0));
        else return;
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      <span className={styles.channelFill} style={{ height: `${level * 100}%` }} aria-hidden />
      <span className={styles.channelHandle} style={{ bottom: `${level * 100}%` }} aria-hidden />
    </div>
  );
}

/** One deck's channel: its gain block over its three bands, over its channel fader. */
const Channel = memo(function Channel({
  deck, track, load, onChannelMute,
}: {
  deck: DeckId;
  track: string | null;
  load: number;
  onChannelMute?: ((deck: DeckId, muted: boolean) => void) | undefined;
}) {
  const [trim, setTrim] = useState(1);
  const [level, setLevel] = useState(1);
  const [autoGain, setAutoGain] = useState(false);
  const [killed, setKilled] = useState<ReadonlySet<EqBand>>(() => new Set());

  // The strip starts flat, so the engine has to as well; and it is left flat,
  // because the layouts without a strip have nothing to show a kill with.
  useEffect(() => {
    flatten(deck);
    return () => flatten(deck);
  }, [deck]);
  // Silent at the mixer, by its trim or its fader: off air for the sync master.
  const muted = trim === 0 || level === 0;
  useEffect(() => { onChannelMute?.(deck, muted); }, [deck, muted, onChannelMute]);
  useEffect(() => () => onChannelMute?.(deck, false), [deck, onChannelMute]);

  const sendLevel = useCallback(
    (next: number) => {
      setLevel(next);
      void getBackend().then((backend) => backend.setChannelLevel(deck, next)).catch(() => {});
    },
    [deck],
  );

  const send = useCallback(
    (next: number) => {
      setTrim(next);
      void (async () => {
        const backend = await getBackend();
        await backend.setChannelTrim(deck, next);
      })().catch(() => {
        // A mixer that cannot reach the engine is a mixer with nothing behind
        // it; the knob still moves, and the deck plays as it did.
      });
    },
    [deck],
  );

  // A-GAIN: while it is lit, turning it on and every load set the knob to the
  // library track's stored Auto Gain, or to unity when it has none. A file
  // from outside the library leaves the knob where it is.
  useEffect(() => {
    if (!autoGain || track === null) return;
    const superseded = new AbortController();
    void (async () => {
      const backend = await getBackend();
      const stored = await backend.trackAutoGain(track);
      if (!superseded.signal.aborted) send(Math.min(stored ?? 1, TRIM_MAX));
    })().catch(() => {
      // Unread, the knob stays where it was, as it does with A-GAIN off.
    });
    return () => superseded.abort();
  }, [autoGain, track, load, send]);

  const toggle = useCallback(
    (band: EqBand) => {
      setKilled((current) => {
        const next = new Set(current);
        if (!next.delete(band)) next.add(band);
        void (async () => {
          const backend = await getBackend();
          await backend.setChannelKill(deck, band, next.has(band));
        })().catch(() => {});
        return next;
      });
    },
    [deck],
  );

  // The kill buttons' commands for this deck (see `src/lib/commands.ts`):
  // the Keyboard pane's kill keys run them (unbound until assigned), the
  // buttons below call the same `toggle`, and a held key is one press.
  const kill = (band: EqBand) => ({ repeat }: CommandInput) => {
    if (!repeat) toggle(band);
    return true;
  };
  useCommands({ eqKillLow: kill("low"), eqKillMid: kill("mid"), eqKillHigh: kill("high") }, deck);
  const platform = useMemo(detectPlatform, []);
  const overrides = keyMap(usePreferencesContext().preferences.keyboard);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const hit = dispatchBinding(event, platform, event.target as HTMLElement | null, overrides);
      if (hit?.action === undefined || hit.deck !== deck || eqKillBand(hit.action) === null) return;
      if (runCommand(hit.action, { scope: deck, repeat: event.repeat })) event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [deck, overrides, platform]);

  const gain = (
    <div className={styles.gain}>
      <span className={styles.readout}>{trimLabel(trim)}</span>
      <Knob label={`Deck ${deck.toUpperCase()} gain`} value={trim} max={TRIM_MAX} text={trimLabel(trim)} onChange={send} />
      {/* Auto Gain, which is what rekordbox's A-GAIN means: a switch per
          deck, off at the start of every session, as rekordbox's is. */}
      <button
        type="button"
        className={styles.caption}
        aria-label={`Deck ${deck.toUpperCase()} A-GAIN`}
        aria-pressed={autoGain}
        data-on={autoGain || undefined}
        onClick={() => setAutoGain((on) => !on)}
      >
        A-GAIN
      </button>
    </div>
  );

  const bands = (
    <div className={styles.bands}>
      {BANDS.map((band) => (
        <div className={styles.bandRow} key={band.id}>
          <EqKnob deck={deck} band={band.id} />
          <button
            type="button"
            className={styles.band}
            aria-pressed={killed.has(band.id)}
            data-killed={killed.has(band.id) || undefined}
            onClick={() => toggle(band.id)}
          >
            {band.label}
          </button>
        </div>
      ))}
    </div>
  );

  return (
    <div className={styles.channel}>
      {gain}
      {bands}
      <ChannelFader deck={deck} level={level} onChange={sendLevel} />
    </div>
  );
});

export interface MixerStripProps {
  /** Told, so the app can keep the fader across a layout change. */
  onCrossfade?: (position: number) => void;
  onOffAirChange?: (deck: DeckId | null) => void;
  /** A channel is silent at the mixer, its trim or its fader at the bottom, or is not. */
  onChannelMute?: (deck: DeckId, muted: boolean) => void;
  /** Where the fader starts: 0 is deck A alone, 1 is deck B alone. */
  crossfade?: number;
  /** What each deck holds, for its A-GAIN. */
  loaded: Record<DeckId, DeckLoad>;
}

export function MixerStrip({ crossfade = 0.5, loaded, onCrossfade, onOffAirChange, onChannelMute }: MixerStripProps) {
  const [at, setAt] = useState(crossfade);
  const track = useRef<HTMLDivElement>(null);

  useEffect(() => {
    void (async () => {
      const backend = await getBackend();
      await backend.setCrossfade(at);
    })().catch(() => {});
    onCrossfade?.(at);
  }, [at, onCrossfade]);

  const position = useRef(crossfade);
  const air = useMemo(() => onOffAirChange && crossfaderAirReporter(onOffAirChange), [onOffAirChange]);
  useEffect(() => {
    air?.move(position.current);
    return () => air?.reset();
  }, [air]);
  const changePosition = useCallback((next: number) => {
    if (position.current === next) return;
    position.current = next;
    // A control move cancels an endpoint hold before React commits its repaint.
    air?.move(next);
    setAt(next);
  }, [air]);

  // Gone with the strip, for the same reason the channels flatten: a fader
  // left at B would keep deck A silent in a layout with no fader to move.
  useEffect(() => () => {
    void (async () => {
      const backend = await getBackend();
      await backend.setCrossfade(0.5);
    })().catch(() => {});
  }, []);

  const move = useCallback((clientX: number) => {
    const box = track.current?.getBoundingClientRect();
    if (!box || box.width === 0) return;
    const raw = (clientX - box.left) / box.width;
    const clamped = Math.min(Math.max(raw, 0), 1);
    // The detent, in the fader's own units.
    const snap = DETENT / box.width;
    changePosition(Math.abs(clamped - 0.5) < snap ? 0.5 : clamped);
  }, [changePosition]);

  // Deck A's channel on the left and deck B's on the right, each beside its
  // deck, and the crossfader across the bottom, A to B, as on a mixer.
  return (
    <div className={styles.strip} role="group" aria-label="Mixer">
      <div className={styles.channels}>
        <Channel deck="a" track={loaded.a.track} load={loaded.a.load} onChannelMute={onChannelMute} />
        <Channel deck="b" track={loaded.b.track} load={loaded.b.load} onChannelMute={onChannelMute} />
      </div>
      <div className={styles.fader}>
        <span className={styles.deckLabel}>A</span>
        <div
          ref={track}
          className={styles.faderTrack}
          role="slider"
          tabIndex={0}
          aria-label="Crossfader"
          aria-orientation="horizontal"
          aria-valuemin={0}
          aria-valuemax={1}
          aria-valuenow={Number(at.toFixed(2))}
          aria-valuetext={at === 0.5 ? "Both decks" : at < 0.5 ? "Towards A" : "Towards B"}
          onPointerDown={(event) => {
            event.currentTarget.setPointerCapture(event.pointerId);
            move(event.clientX);
          }}
          onPointerMove={(event) => {
            if (event.buttons === 0) return;
            move(event.clientX);
          }}
          onDoubleClick={() => changePosition(0.5)}
          onKeyDown={(event) => {
            if (event.key === "ArrowLeft") changePosition(Math.max(position.current - 0.05, 0));
            if (event.key === "ArrowRight") changePosition(Math.min(position.current + 0.05, 1));
          }}
        >
          <span className={styles.faderHandle} style={{ left: `${at * 100}%` }} aria-hidden />
        </div>
        <span className={styles.deckLabel}>B</span>
      </div>
    </div>
  );
}
