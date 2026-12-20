/** RBXport's own cue automation; rekordbox's Preferences has no Cues pane. */
import { useTranslation } from "@/i18n";
import { usePreferencesContext } from "@/store/usePreferences";
import styles from "./Preferences.module.css";
import { Section, Toggle } from "./controls";

export function CuesPane() {
  const { preferences, update } = usePreferencesContext();
  const t = useTranslation();
  return (
    <Section title={t("Cues")}>
      <p className={styles.analysisIntro}>
        {t("These settings apply to cue edits you make after turning them on. To update existing tracks, select them and choose Track › Cue Tools.")}
      </p>
      <div className={styles.analysisSwitch}>
        <Toggle
          label={t("Automatically create and sync a memory cue for each hot cue")}
          checked={preferences.cues.autoMemory}
          onChange={(autoMemory) => update("cues", { autoMemory })}
        />
        <p>{t("Setting a hot cue also sets a memory cue at the same position, unless one is already there or the track has 10 memory cues. When you rename a hot cue, change its color or move it, the memory cue at its position changes to match, taking the nearest of the 8 memory cue colors. Deleting the hot cue leaves the memory cue in place, and editing a memory cue leaves its hot cue as it is.")}</p>
      </div>
      <div className={styles.analysisSwitch}>
        <Toggle
          label={t("Automatically replace track comments with hot cue comments")}
          checked={preferences.cues.syncComments}
          onChange={(syncComments) => update("cues", { syncComments })}
        />
        <p>{t('Naming, reordering or deleting a hot cue rewrites the whole track comment from the hot cue names, for example "A: intro, B: drop". Names that start with the word "Cue", such as "Cue 1", are skipped. A track without named hot cues keeps its current comment.')}</p>
      </div>
    </Section>
  );
}
