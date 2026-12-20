/**
 * Track › Import Mixed In Key Cues: what the status line says afterwards.
 */
import type { MikCueReport } from "@/ipc/types";

const tracks = (n: number) => `${n} track${n === 1 ? "" : "s"}`;

/** "Imported 16 Mixed In Key cues into 2 tracks. Skipped 1: 1 already had cues." */
export function mikCueSummary(report: MikCueReport): string {
  const imported = report.tracks > 0
    ? `Imported ${report.cues} Mixed In Key cue${report.cues === 1 ? "" : "s"} into ${tracks(report.tracks)}.`
    : "No Mixed In Key cues imported.";
  const reasons = [
    report.hadCues > 0 ? `${report.hadCues} already had cues` : "",
    report.notAnalysed > 0 ? `${report.notAnalysed} not analysed by Mixed In Key` : "",
    report.noGrid > 0 ? `${report.noGrid} without a beat grid` : "",
  ].filter((reason) => reason !== "");
  const skipped = report.hadCues + report.notAnalysed + report.noGrid;
  return reasons.length === 0 ? imported : `${imported} Skipped ${tracks(skipped)}: ${reasons.join(", ")}.`;
}
