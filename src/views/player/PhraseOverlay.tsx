/**
 * Phrase (Enlarged Waveform): the track's phrases as translucent blocks
 * along the bottom of the detail waveform, each in its phrase's colour, with
 * its name at its start while "Always show types of phrases" is on. This is
 * rekordbox's overlay on its enlarged waveform.
 *
 * Drawn in the detail's sliding layer over the slice of the track it shows,
 * as the cue markers are, so the blocks move with the waveform under the
 * fixed playhead.
 */
import { memo } from "react";

import { phraseSpans } from "@/lib/player";
import styles from "./PhraseOverlay.module.css";

export const PhraseOverlay = memo(function PhraseOverlay({
  phrases, totalMs, beatMs, window, labels,
}: {
  phrases: readonly { timeMs: number | null; beat: number; label: string }[];
  totalMs: number;
  /** Milliseconds a beat lasts, for phrases the beat grid did not reach. */
  beatMs: number;
  /** The slice of the track the layer spans, as fractions of it. */
  window: { from: number; to: number };
  /** "Always show types of phrases": each block's name, or its colour alone. */
  labels: boolean;
}) {
  const span = Math.max(window.to - window.from, 1e-6);
  return (
    <div className={styles.overlay} data-testid="player-phrase-overlay" aria-hidden>
      {phraseSpans(phrases, totalMs, beatMs).map((phrase) => {
        const from = Math.max(phrase.from, window.from);
        const to = Math.min(phrase.to, window.to);
        if (to <= from) return null;
        return (
          <span
            key={`${phrase.from}-${phrase.label}`}
            className={styles.block}
            data-kind={phrase.kind}
            style={{ left: `${((from - window.from) / span) * 100}%`, width: `${((to - from) / span) * 100}%` }}
          >
            {/* The name belongs to the phrase's start, so a block cut by the
                layer's edge carries none. */}
            {labels && phrase.from >= window.from ? phrase.label : ""}
          </span>
        );
      })}
    </div>
  );
});
