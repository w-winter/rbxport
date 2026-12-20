import { useState } from "react";
import { createPortal } from "react-dom";
import { faderToTempo, nextTempoRange, tempoRangeEnds, tempoRangeLabel, tempoToFader, type TempoRange } from "@/lib/player";
import styles from "./TempoField.module.css";

/**
 * A CDJ fader: down increases tempo, and the midpoint is always unity. The
 * range is the deck's, which the 2 PLAYER BPM circle shares.
 */
export function TempoSlider({ tempo, onTempo, range, onRange, idle, synced, masterTempo, onReset, resetLocked, onUnlock }: {
  tempo: number;
  onTempo: (tempo: number) => void;
  range: TempoRange;
  onRange: (range: TempoRange) => void;
  idle: boolean;
  synced: boolean;
  /** MASTER TEMPO under the range; null leaves it out, as 2 PLAYER does, which has MT beside CUE. */
  masterTempo: { on: boolean; onChange: (on: boolean) => void } | null;
  onReset: () => void;
  resetLocked: boolean;
  onUnlock: () => void;
}) {
  const [cursor, setCursor] = useState<{ x: number; y: number; tempo: number } | null>(null);
  const ends = tempoRangeEnds(range);
  const disabled = idle || synced || resetLocked;
  const move = (event: React.PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const next = faderToTempo(2 * (event.clientY - rect.top) / Math.max(1, rect.height) - 1, range);
    onTempo(next);
    setCursor({ x: rect.left, y: event.clientY, tempo: next });
  };
  return (
    <aside className={styles.sideSlider} aria-label="Tempo slider">
      <button className={styles.range} aria-label="Tempo range" onClick={() => onRange(nextTempoRange(range))}>
        {tempoRangeLabel(range)}
      </button>
      {masterTempo ? (
        <button className={styles.range} aria-label="Master tempo" aria-pressed={masterTempo.on}
          data-on={masterTempo.on ? "" : undefined} disabled={idle} onClick={() => masterTempo.onChange(!masterTempo.on)}>MASTER TEMPO</button>
      ) : null}
      <div className={styles.faderRow}>
        <button className={styles.resetLock} aria-label="Reset tempo" aria-pressed={resetLocked}
          data-on={resetLocked ? "" : undefined} disabled={idle}
          onClick={resetLocked ? onUnlock : onReset}>RESET</button>
        <div className={styles.track} role="slider" aria-label="Tempo" aria-orientation="vertical"
          aria-valuemin={-ends.down} aria-valuemax={ends.up} aria-valuenow={Number(((tempo - 1) * 100).toFixed(2))}
          aria-disabled={disabled} tabIndex={disabled ? -1 : 0}
          onPointerDown={(event) => {
            if (disabled || event.button !== 0) return;
            event.currentTarget.setPointerCapture(event.pointerId);
            move(event);
          }}
          onPointerMove={(event) => { if (!disabled && event.currentTarget.hasPointerCapture(event.pointerId)) move(event); }}
          onPointerUp={(event) => { setCursor(null); if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId); }}
          onLostPointerCapture={() => setCursor(null)}
          onPointerCancel={() => setCursor(null)}
          onKeyDown={(event) => {
            if (disabled) return;
            if (event.key === "Home") onTempo(1);
            else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
              const next = tempo + (event.key === "ArrowDown" ? 0.001 : -0.001);
              onTempo(Math.max(faderToTempo(-1, range), Math.min(faderToTempo(1, range), next)));
            } else return;
            event.preventDefault();
            event.stopPropagation();
          }}>
          <span className={styles.centre} aria-hidden />
          <span className={styles.knob} style={{ top: `${(tempoToFader(tempo, range) + 1) * 50}%` }} aria-hidden />
        </div>
      </div>
      {cursor && !disabled ? createPortal(
        <output className={styles.cursorReadout} style={{ left: cursor.x, top: cursor.y }}>
          {`${cursor.tempo >= 1 ? "+" : ""}${((cursor.tempo - 1) * 100).toFixed(2)}%`}
        </output>, document.body,
      ) : null}
    </aside>
  );
}
