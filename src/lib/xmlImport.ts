import { getBackend } from "@/ipc/client";
import type { Backend, ConfirmLoadTags, ConfirmReplace, XmlImportReport } from "@/ipc/types";

type Translate = (text: string, values?: Readonly<Record<string, string | number>>) => string;
type Note = { text: string; failed: boolean; busy?: boolean } | null;

/**
 * rekordbox's question before an xml or iTunes playlist import replaces
 * lists that already stand under the same name, asked OK/Cancel under the
 * title "Import". [OBS static, rekordbox 7.2.19 arm64:
 * `browse::TreeViewer::treeMessageImportPlaylistFromBridge` @0x101569848-
 * 0x1015698c8 joins the two translated sentences with "\n" and calls
 * `BrowseAlertWindow::showOkCancelBox`; Cancel imports nothing.]
 */
export function askToReplaceLists(backend: Pick<Backend, "confirm">, t: Translate): Promise<boolean> {
  const message = `${t("One or several lists with the same name already exist.")}\n${t("Do you want to replace them with the one you're importing?")}`;
  return backend.confirm(message, { yes: t("OK"), no: t("Cancel"), title: t("Import") });
}

/**
 * The question before a rekordbox xml import loads its tags into tracks
 * already in the library, asked once for all of them, Yes/No under the title
 * "Import". rekordbox asks it once per track, with a "Don't ask me again"
 * box that applies the answer to the rest [OBS static, rekordbox 7.3.0 arm64:
 * `rekordbox::ImportXmlTrackAlert`, shown from
 * `BrowseHelper::prepareForImportXmlTracks`]; its second sentence is
 * rekordbox's own.
 */
export function askToLoadTags(backend: Pick<Backend, "confirm">, t: Translate, count: number): Promise<boolean> {
  const found = count === 1
    ? t("This track already exists in the current collection.")
    : t("{count} tracks already exist in the current collection.", { count: count.toLocaleString() });
  const message = [
    found,
    t("Do you want to load information in the tag of the library being imported?"),
    t("Keys are not loaded into tracks locked against analysis."),
  ].join("\n");
  return backend.confirm(message, { yes: t("Yes"), no: t("No"), title: t("Import") });
}

/** The questions an import may ask before it writes. */
interface ImportQuestions {
  replace: ConfirmReplace;
  loadTags: ConfirmLoadTags;
}

/** The status line after File › Import rekordbox xml or iTunes Library. */
export function importSummary(imported: XmlImportReport): string {
  const parts = [
    `${imported.imported} track${imported.imported === 1 ? "" : "s"} imported`,
    imported.existing > 0 ? `${imported.existing} already here` : "",
    imported.tagsLoaded > 0 ? `tags loaded on ${imported.tagsLoaded}` : "",
    imported.skipped.length > 0 ? `${imported.skipped.length} skipped` : "",
    `${imported.playlists} playlist${imported.playlists === 1 ? "" : "s"}`,
    imported.cues > 0 ? `${imported.cues} cue${imported.cues === 1 ? "" : "s"}` : "",
  ].filter((part) => part !== "");
  return `${parts.join(", ")}.`;
}

/**
 * File › Import rekordbox xml or Import iTunes Library: picks the file,
 * imports it with its progress on the status line, and hands what landed to
 * `landed`. Before replacing lists already in the library it asks
 * rekordbox's question (#152); Cancel imports nothing.
 */
export function importCollection(
  source: "rekordbox" | "itunes",
  t: Translate,
  setNote: (note: Note) => void,
  landed: (backend: Backend, imported: XmlImportReport) => Promise<void>,
): Promise<void> {
  return runImport(
    source === "itunes" ? "Choosing the iTunes Library.xml…" : "Choosing a rekordbox XML file…",
    (backend, ask) => source === "itunes" ? backend.importItunes(ask.replace) : backend.importXml(ask.replace, ask.loadTags),
    t, setNote, landed,
  );
}

/**
 * The tree's rekordbox xml › Import Playlist: imports the picked folders and
 * playlists — `xml:<index>` ids — of the file at `path`, as a whole file is
 * imported, with the same progress, question and summary.
 */
export function importXmlPlaylists(
  path: string,
  ids: readonly string[],
  t: Translate,
  setNote: (note: Note) => void,
  landed: (backend: Backend, imported: XmlImportReport) => Promise<void>,
): Promise<void> {
  return runImport("Importing…", (backend, ask) => backend.importXmlSelected(path, ids, ask.replace, ask.loadTags), t, setNote, landed);
}

/**
 * Import To Collection over tracks of the tree's rekordbox xml section: the
 * tracks of the file at `path` whose files are at `paths`, imported through
 * the file, with its tags and cues, the same progress and summary, and the
 * question about tracks already in the library.
 */
export function importXmlTracks(
  path: string,
  paths: readonly string[],
  t: Translate,
  setNote: (note: Note) => void,
  landed: (backend: Backend, imported: XmlImportReport) => Promise<void>,
): Promise<void> {
  return runImport("Importing…", (backend, ask) => backend.importXmlTracks(path, paths, ask.loadTags), t, setNote, landed);
}

/** An import with its progress on the status line, its question before replacing, and its summary. */
async function runImport(
  starting: string,
  start: (backend: Backend, ask: ImportQuestions) => Promise<XmlImportReport | null>,
  t: Translate,
  setNote: (note: Note) => void,
  landed: (backend: Backend, imported: XmlImportReport) => Promise<void>,
): Promise<void> {
  setNote({ text: starting, failed: false });
  let stopProgress = () => {};
  let finished = false;
  try {
    const backend = await getBackend();
    stopProgress = backend.onImportProgress((p) => {
      if (finished) return;
      setNote({
        text: p.total > 0
          ? t("Importing {done} of {total} tracks…", { done: p.done.toLocaleString(), total: p.total.toLocaleString() })
          : t("Importing…"),
        failed: false,
        busy: true,
      });
    });
    const imported = await start(backend, {
      replace: () => askToReplaceLists(backend, t),
      loadTags: (count) => askToLoadTags(backend, t, count),
    });
    if (imported === null) {
      setNote(null);
      return;
    }
    setNote({ text: importSummary(imported), failed: false });
    await landed(backend, imported);
  } catch (e) {
    setNote({ text: e instanceof Error ? e.message : "That XML could not be imported.", failed: true });
  } finally {
    finished = true;
    stopProgress();
  }
}
