import { getBackend } from "@/ipc/client";
import { TREE_ROOT, type Backend, type FolderPlaylistReport } from "@/ipc/types";
import type { FolderDropClash } from "@/lib/preferences";

type Translate = (text: string, values?: Readonly<Record<string, string | number>>) => string;

/** What a drop of folders onto the playlist tree came to. */
export interface FolderDropResult {
  /** The status line to show. */
  message: string;
  /** True when the drop held no folder at all, so it is a refusal. */
  refused: boolean;
  /** The tracks that landed, for Auto Analysis. */
  tracks: { id: string; title: string }[];
}

/** What to do with one dropped folder whose name a list beside it has. */
export type FolderClashChoice = Exclude<FolderDropClash, "ask">;

/** The answer to the Ask me question, and whether it holds for the rest of the drop. */
export interface FolderClashAnswer {
  choice: FolderClashChoice;
  /** Use this answer for every later clash of the same drop, without asking. */
  all: boolean;
}

/**
 * Preferences › Playlists' choice for a same-named folder, and how to ask
 * when that choice is Ask me: `ask` hears the folder's name.
 */
export interface FolderClashPolicy {
  mode: FolderDropClash;
  ask: (name: string) => Promise<FolderClashAnswer>;
}

/**
 * Folders dragged in from outside the app and dropped on the Playlists root
 * or a playlist folder: each becomes a playlist under `parent`, named after
 * it and holding every audio file under it, subfolders flattened in. This is
 * what rekordbox 7.2.19 does (`TreeViewer::treeMessageImportExternalFoldersToList`
 * 0x1015677ec) [OBS, static]: a loose file in the drop is ignored and a
 * folder with no audio makes nothing.
 *
 * A list that already has the folder's name is where rbxport parts from
 * rekordbox, which asks about each one (#355, Chris's 2026-10-12 decision):
 * `clash.mode` says what happens. `copy` (the default) keeps the old list and
 * imports the folder beside it under the next free name, which the summary
 * reports; `replace` replaces the old list, and the summary says how many
 * lists and track entries that removed (each replacement is one Edit > Undo
 * step, #426); `keep` leaves
 * it and skips the folder; only `ask` asks, and an answer given for the rest
 * of the drop is not asked again.
 *
 * rekordbox reads the drop's insert index once and puts every folder there,
 * so a later folder lands before an earlier one; each call gets the index the
 * previous one settled on.
 *
 * Each folder is one backend call and one transaction, so a Stop (`signal`)
 * lands between folders: the folders before it are whole playlists, the
 * ones after are not touched (#291). A Stop pressed while Ask me is waiting
 * for an answer leaves that folder untouched too. `progress` hears how many
 * folders are done after each.
 *
 * Kept out of `App` so the initial bundle does not carry it.
 */
export function importFolderDrop(
  backend: Pick<Backend, "importFolderPlaylist">,
  parent: string,
  paths: readonly string[],
  t: Translate,
  clash: FolderClashPolicy,
  signal?: AbortSignal,
  progress: (done: number) => void = () => undefined,
): Promise<FolderDropResult> {
  return importAsPlaylists(
    (path, ...rest) => backend.importFolderPlaylist(path, parent, ...rest),
    {
      noSource: t("Drop folders onto Playlists or a playlist folder to make playlists of them."),
      nothingMade: t("No playlist was made: the folders hold no audio files."),
      copied: (name, copy) => t("A list named {name} was already there, so the folder was imported as {copy}.", { name, copy }),
    },
    null, paths, t, clash, signal, progress,
  );
}

/**
 * Import Playlist: M3U, M3U8 and PLS files, each made into a playlist under
 * `parent` named after it, holding the files it lists (see
 * `Backend.importPlaylistFile`). The first goes to `at` among `parent`'s
 * children (`null`: the end), and each after it to the same index, so a
 * later file lands before an earlier one; a same-named list is handled as a
 * folder drop handles one (`clash`), and a Stop (`signal`) lands between
 * files. A file that cannot be read is skipped and reported.
 */
export function importPlaylistFiles(
  backend: Pick<Backend, "importPlaylistFile">,
  parent: string,
  at: number | null,
  paths: readonly string[],
  t: Translate,
  clash: FolderClashPolicy,
  signal?: AbortSignal,
  progress: (done: number) => void = () => undefined,
): Promise<FolderDropResult> {
  return importAsPlaylists(
    (path, ...rest) => backend.importPlaylistFile(path, parent, ...rest),
    {
      noSource: null,
      nothingMade: t("No playlist was made."),
      copied: (name, copy) => t("A list named {name} was already there, so the playlist was imported as {copy}.", { name, copy }),
    },
    at, paths, t, clash, signal, progress,
  );
}

/** One path of a batch made into a playlist under the batch's parent. */
type ImportOne = (path: string, replace: string | undefined, at: number | null, copy?: boolean) => Promise<FolderPlaylistReport>;

/** How a batch's outcome reads, by what its paths are. */
interface BatchWords {
  /** The refusal when no path could make a playlist at all; null to say `nothingMade` instead. */
  noSource: string | null;
  /** The summary when nothing was made, kept or stopped. */
  nothingMade: string;
  /** The note for a playlist imported beside a same-named list as `copy`. */
  copied: (name: string, copy: string) => string;
}

/**
 * The loop under [`importFolderDrop`] and [`importPlaylistFiles`]: each path
 * in turn, starting at index `start`, with a same-named list answered by
 * `clash`.
 */
async function importAsPlaylists(
  importOne: ImportOne,
  words: BatchWords,
  start: number | null,
  paths: readonly string[],
  t: Translate,
  clash: FolderClashPolicy,
  signal: AbortSignal | undefined,
  progress: (done: number) => void,
): Promise<FolderDropResult> {
  const batch = new Batch(start, clash.mode === "ask" ? null : clash.mode);
  let done = 0;
  for (const path of paths) {
    if (signal?.aborted) break;
    try {
      if (await importPath(importOne, path, batch, clash, signal) === "stopped") break;
    } finally {
      done += 1;
      progress(done);
    }
  }
  return batch.summary(words, t, signal?.aborted === true);
}

/** One path of a batch imported, a same-named list answered first. "stopped" when a Stop came while asking. */
async function importPath(
  importOne: ImportOne,
  path: string,
  batch: Batch,
  clash: FolderClashPolicy,
  signal: AbortSignal | undefined,
): Promise<"stopped" | "done"> {
  const first = await importOne(path, undefined, batch.at, batch.settled === "copy");
  batch.placed(first);
  if (first.folder) batch.sources += 1;
  if (!first.conflict) {
    batch.record(first);
    return "done";
  }
  let choice = batch.settled;
  if (choice === null) {
    const answer = await clash.ask(first.name);
    // Stopped while the question was up: this path is not touched.
    if (signal?.aborted) return "stopped";
    choice = answer.choice;
    if (answer.all) batch.settled = choice;
  }
  if (choice === "keep") {
    batch.kept += 1;
    return "done";
  }
  const result = choice === "replace"
    ? await importOne(path, first.conflict, batch.at)
    : await importOne(path, undefined, batch.at, true);
  batch.placed(result);
  batch.record(result);
  return "done";
}

/** What a batch has come to so far, and where its next playlist goes. */
class Batch {
  /** The index the next playlist goes to among the parent's children; null for the end. */
  at: number | null;
  /** The choice every clash of this batch gets without asking, once known. */
  settled: FolderClashChoice | null;
  /** Paths that could make a playlist at all. */
  sources = 0;
  /** Paths left out because a same-named list was kept. */
  kept = 0;
  private readonly made: string[] = [];
  private readonly renamed: { name: string; copy: string }[] = [];
  private readonly replaced: { name: string; lists: number; tracks: number }[] = [];
  private readonly tracks: { id: string; title: string }[] = [];
  private readonly skipped: string[] = [];

  constructor(at: number | null, settled: FolderClashChoice | null) {
    this.at = at;
    this.settled = settled;
  }

  /** Takes the index the backend settled on, for the next path. */
  placed(result: FolderPlaylistReport): void {
    this.at = result.at ?? this.at;
  }

  /** A path's import, as it ended. */
  record(result: FolderPlaylistReport): void {
    if (result.playlist) {
      this.made.push(result.renamed ?? result.name);
      if (result.renamed) this.renamed.push({ name: result.name, copy: result.renamed });
      if (result.replaced) this.replaced.push({ name: result.name, ...result.replaced });
    }
    this.tracks.push(...result.tracks);
    this.skipped.push(...result.skipped);
  }

  /** The status line for the whole batch, and the tracks it imported. */
  summary(words: BatchWords, t: Translate, stopped: boolean): FolderDropResult {
    const tracks = this.tracks;
    if (this.sources === 0 && !stopped && words.noSource !== null) {
      return { message: words.noSource, refused: true, tracks };
    }
    const copies = this.renamed.map(({ name, copy }) => ` ${words.copied(name, copy)}`).join("");
    const replacements = this.replaced
      .map(({ name, lists, tracks }) => ` ${t(
        "Replaced the old {name}. Lists removed: {lists}. Tracks taken out of them: {tracks}; they stay in the collection.",
        { name, lists, tracks },
      )}`)
      .join("");
    // The first skipped file and why, so a lone skip explains itself.
    const count = this.skipped.length;
    const tail = count === 0
      ? ""
      : ` ${count === 1 ? t("1 file skipped.") : t("{count} files skipped.", { count })} ${this.skipped[0]}.`;
    const message = this.made.length === 0
      ? `${this.kept > 0 || stopped ? t("No playlist was made.") : words.nothingMade}${tail}`
      : `${t("Made playlists: {names}.", { names: this.made.join(", ") })}${replacements}${copies}${tail}`;
    return { message, refused: false, tracks };
  }
}

/**
 * A folder drop, its paths already resolved: runs [`importFolderDrop`],
 * refreshes the tree and says how it went on the status line. `target` is a
 * playlist folder's id, or `"playlists"` for the Playlists root; `clash` is
 * what a same-named list does. It runs as a status-bar job, whose `signal`
 * stops it between folders and whose `progress` hears each folder done.
 */
export async function dropFolders(
  target: string,
  paths: string[],
  t: Translate,
  report: (message: string) => void,
  refuse: (message: string) => void,
  refreshTree: (backend: Backend) => Promise<void>,
  /** Queues the new tracks for analysis; absent while Auto Analysis is off. */
  analyse: ((tracks: { id: string; title: string }[]) => void) | undefined,
  clash: FolderClashPolicy,
  signal?: AbortSignal,
  progress?: (done: number) => void,
): Promise<void> {
  const parent = target === "playlists" ? TREE_ROOT : target;
  await settleBatch(
    (backend) => importFolderDrop(backend, parent, paths, t, clash, signal, progress),
    "Those folders could not be imported.", report, refuse, refreshTree, analyse,
  );
}

/**
 * Import Playlist, its files already picked: runs [`importPlaylistFiles`]
 * into `parent` from index `at`, refreshes the tree and says how it went,
 * as [`dropFolders`] does for a drop.
 */
export async function importPlaylistFilesInto(
  parent: string,
  at: number | null,
  paths: string[],
  t: Translate,
  report: (message: string) => void,
  refuse: (message: string) => void,
  refreshTree: (backend: Backend) => Promise<void>,
  /** Queues the new tracks for analysis; absent while Auto Analysis is off. */
  analyse: ((tracks: { id: string; title: string }[]) => void) | undefined,
  clash: FolderClashPolicy,
  signal?: AbortSignal,
  progress?: (done: number) => void,
): Promise<void> {
  await settleBatch(
    (backend) => importPlaylistFiles(backend, parent, at, paths, t, clash, signal, progress),
    "Those playlists could not be imported.", report, refuse, refreshTree, analyse,
  );
}

/** A batch run to its end: its summary said, its new tracks queued, and the tree re-read even after a failure, since the paths before it are playlists. */
async function settleBatch(
  batch: (backend: Backend) => Promise<FolderDropResult>,
  failure: string,
  report: (message: string) => void,
  refuse: (message: string) => void,
  refreshTree: (backend: Backend) => Promise<void>,
  analyse: ((tracks: { id: string; title: string }[]) => void) | undefined,
): Promise<void> {
  const backend = await getBackend();
  try {
    const done = await batch(backend);
    (done.refused ? refuse : report)(done.message);
    if (done.tracks.length > 0) analyse?.(done.tracks);
  } catch (e) {
    refuse(e instanceof Error ? e.message : failure);
  } finally {
    await refreshTree(backend);
  }
}
