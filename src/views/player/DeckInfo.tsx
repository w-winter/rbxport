/**
 * The INFO tab beside the deck: `Show INFO Panel` in `german.lang`.
 *
 * `[DOC]` The rekordbox 6.0.0 manual, p.57, lists what the panel holds and
 * pictures it: the rating's five stars, a hairline, the colour as a dot and
 * its name, a hairline, the comment behind a speech bubble, a hairline, then
 * four plain lines — file type, file size, sample rate, bit rate. No labels;
 * no title, artist, BPM, key or time, which the deck's own header already
 * shows. Every size here is measured off that graphic and recorded as a
 * token source.
 *
 * `[ASSUME]` That 7.2.11 draws the tab the same way. No capture of tonight's
 * has the INFO tab selected — every one shows MEMORY — so the box it fills
 * is measured from the MEMORY list, the face from the MEMORY rows, and the
 * arrangement inside it from the manual.
 *
 * The rating and the comment are edited here too, through the same edits
 * the browser and the information panel make: a click on a star rates the
 * track (on the star already set, clears it), and a double click on the
 * comment opens it for typing, which Enter or leaving the box saves and
 * Escape abandons.
 */
import { memo, useEffect, useRef, useState } from "react";

import type { RowDto, TrackDetails } from "@/ipc/types";
import { CommentIcon } from "@/components/icons";
import { deckInfo } from "./deckInfoLines";
import { RatingStar } from "@/components/RatingStar";
import { useColorNames } from "@/store/useColorNames";
import { useTooltip } from "@/store/usePreferences";
import styles from "./DeckInfo.module.css";

export const DeckInfo = memo(function DeckInfo({
  track, details, onRate, onComment,
}: {
  track: RowDto | null;
  details: TrackDetails | null;
  /** Rates the loaded track, 0 to 5; absent where it cannot be edited. */
  onRate?: ((stars: number) => void) | undefined;
  /** Saves the loaded track's comment; absent where it cannot be edited. */
  onComment?: ((comment: string) => void) | undefined;
}) {
  const info = deckInfo(track, details, useColorNames(track?.deviceSource ?? (track?.id.startsWith("file:") ? null : undefined)));
  const rate = track ? onRate : undefined;
  return (
    <div className={styles.info} data-testid="deck-info">
      {rate ? (
        <div className={styles.rating} role="radiogroup" aria-label={`Rating ${info.rating} of 5`}>
          {[1, 2, 3, 4, 5].map((star) => (
            <button
              key={star}
              type="button"
              className={styles.star}
              role="radio"
              aria-checked={info.rating === star}
              aria-label={`${star} of 5`}
              // The star already set clears the rating, as in the browser.
              onClick={() => rate(info.rating === star ? 0 : star)}
            >
              <RatingStar lit={info.rating >= star} className={styles.starIcon} />
            </button>
          ))}
        </div>
      ) : (
        <div className={styles.rating} aria-label={`Rating ${info.rating} of 5`}>
          {[1, 2, 3, 4, 5].map((star) => (
            <span key={star} aria-hidden><RatingStar lit={info.rating >= star} className={styles.starIcon} /></span>
          ))}
        </div>
      )}
      <div className={styles.color} data-testid="deck-info-color">
        {info.color ? (
          <>
            <span className={styles.dot} data-color={info.dot} aria-hidden />
            <span className={styles.line} data-i18n-ignore>{info.color}</span>
          </>
        ) : null}
      </div>
      <CommentLine
        shown={info.comment}
        // The record's own comment, not the dash an empty one is shown as.
        comment={details?.comment ?? track?.comment ?? ""}
        onComment={track ? onComment : undefined}
      />
      <div className={styles.file} data-testid="deck-info-file">
        {info.file.map((line, at) => (
          // Four fixed lines, so the block does not jump between a track
          // and none; the position is the key because the lines are the
          // same four facts in the same order every time.
          <span key={at} className={styles.line}>{line}</span>
        ))}
      </div>
    </div>
  );
});

/**
 * The comment under its bubble. A double click anywhere on the line opens it
 * for typing where it can be edited; Enter or leaving the box saves it,
 * Shift+Enter starts a new line, and Escape puts it back as it was.
 */
function CommentLine({ shown, comment, onComment }: {
  shown: string;
  comment: string;
  onComment: ((comment: string) => void) | undefined;
}) {
  const tip = useTooltip();
  const [draft, setDraft] = useState<string | null>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const abandoned = useRef(false);
  const editing = draft !== null;
  useEffect(() => {
    if (editing) box.current?.select();
  }, [editing]);
  return (
    <div
      className={styles.comment}
      title={onComment && !editing ? tip("Double-click to edit the comment") : undefined}
      onDoubleClick={onComment && !editing ? () => setDraft(comment) : undefined}
    >
      <CommentIcon className={styles.bubble} />
      {editing ? (
        <textarea
          ref={box}
          className={styles.commentInput}
          aria-label="Comment"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            // Typed text is the box's, not the deck's keys.
            event.stopPropagation();
            if (event.key === "Escape") {
              abandoned.current = true;
              event.currentTarget.blur();
            } else if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              event.currentTarget.blur();
            }
          }}
          onBlur={() => {
            if (!abandoned.current && draft !== comment) onComment?.(draft);
            abandoned.current = false;
            setDraft(null);
          }}
        />
      ) : (
        <span className={styles.commentText} data-testid="deck-info-comment">{shown}</span>
      )}
    </div>
  );
}
