import { useEffect, useRef, useState } from "react";

import { formatBpm } from "@/lib/format";
import { MAX_TEMPO, MIN_TEMPO } from "@/lib/sync";
import styles from "./TempoField.module.css";

/**
 * The deck's BPM, edited by a double click. A click does nothing else: the
 * tempo slider shows and hides only with View › Layout › Media Player ›
 * Display Tempo slider.
 */
export function BpmReadout({ bpmX100, baseBpmX100, onBpmChange, className }: {
  bpmX100: number;
  baseBpmX100: number;
  onBpmChange: (bpm: number) => void;
  className?: string | undefined;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (editing) input.current?.select();
  }, [editing]);

  const valid = (value: string) => {
    const bpm = Number(value);
    return /^\d+(?:\.\d{1,2})?$/.test(value.trim()) && Number.isFinite(bpm)
      && baseBpmX100 > 0 && bpm >= baseBpmX100 / 100 * MIN_TEMPO
      && bpm <= baseBpmX100 / 100 * MAX_TEMPO;
  };
  const commit = () => {
    if (valid(draft)) onBpmChange(Number(draft));
    setEditing(false);
  };

  if (editing) return (
    <input
      ref={input}
      className={`${styles.tempoInput} ${className ?? ""}`}
      aria-label="Player tempo in BPM"
      inputMode="decimal"
      value={draft}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === "Escape") setEditing(false);
        else if (event.key === "Enter") event.currentTarget.blur();
      }}
    />
  );

  return (
    <span className={`${styles.bpmReadout} ${className ?? ""}`}
      title="Double-click to enter BPM"
      data-testid="player-bpm"
      onDoubleClick={() => {
        setDraft(formatBpm(bpmX100));
        setEditing(true);
      }}>
      {formatBpm(bpmX100)}
    </span>
  );
}
