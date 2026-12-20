//! Import Mixed In Key Cues: the cue points Mixed In Key 12 found for the
//! selected tracks, read from its own database, as hot cues A onward and a
//! memory cue at each.
//!
//! Mixed In Key keeps its results in `~/Library/MixedInKey/MIK12/store.mik12db`,
//! a SQLite file read here read-only: `songs.file_path` names the file,
//! `song_beats.beat_times` holds every beat as little-endian `f64` seconds,
//! and `cue_points.time` each cue in seconds [OBS: Mixed In Key 12.0.4,
//! 2026-12-20].
//!
//! Its timeline is not rekordbox's: on MP3s its beats sit about 45 to 55 ms
//! before the same beats on rekordbox's grid, by an amount that varies from
//! track to track. Each track's cues are moved by that track's own offset
//! between Mixed In Key's beats and the grid, which keeps every cue where Mixed
//! In Key put it relative to the music [OBS: on 605 of 699 tracks whose cues
//! came from Mixed In Key 10's rekordbox export, every cue had moved by exactly
//! this offset, to within 1 ms].

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use rbl_db::write::{CueRevision, CueRow, Writer};
use rbl_db::DbError;
use rbl_index::Cue;
use serde::{Deserialize, Serialize};
use tauri::State;
use unicode_normalization::UnicodeNormalization;

use super::tools::Batch;
use super::{CUE_TOLERANCE_MS, MEMORY_LIMIT};
use crate::analysis::FIRST_BEAT_CUE_TOLERANCE_MS;
use crate::commands::{announce_history, blocking, write_error};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::state::{AppState, LibraryEdit};

/// Mixed In Key 12's database, under the home folder.
const MIK_DATABASE: &str = "Library/MixedInKey/MIK12/store.mik12db";

/// What happens to the cues a track already has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Import only into a track with no cues of its own: none at all, or just
    /// the one cue an analysis option sets on the first beat or the first
    /// downbeat (rekordbox's "Set to 1.1Bars" sets a hot or a memory cue there).
    KeepExisting,
    /// Delete the track's hot cues and memory cues first, loops kept.
    ReplaceExisting,
}

impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::KeepExisting => "Import Mixed In Key Cues",
            Self::ReplaceExisting => "Import Mixed In Key Cues, Replacing Existing",
        }
    }
}

/// Mixed In Key's analysis of one file, in milliseconds on its own timeline.
/// Both lists are non-empty: a song without beats or cues is not one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Analysis {
    beats_ms: Vec<f64>,
    cues_ms: Vec<f64>,
}

/// A library track's beat grid as rbxport shows it, grid offset included.
#[derive(Debug, Clone, Default)]
pub(crate) struct Grid {
    beats_ms: Vec<u32>,
    first_downbeat_ms: Option<u32>,
}

impl Grid {
    /// From `(time_ms, beat_number, tempo_x100)` in time order, as
    /// `read_beat_grid` gives it.
    pub(crate) fn of(beats: &[(u32, u8, u16)]) -> Self {
        Self {
            beats_ms: beats.iter().map(|&(ms, _, _)| ms).collect(),
            first_downbeat_ms: beats.iter().find(|&&(_, number, _)| number == 1).map(|&(ms, _, _)| ms),
        }
    }

    /// Where an analysis option would have set a cue: the first beat, or the
    /// first downbeat (rekordbox's 1.1 Bars).
    fn is_automatic_cue_at(&self, ms: u32) -> bool {
        [self.beats_ms.first().copied(), self.first_downbeat_ms]
            .into_iter()
            .flatten()
            .any(|at| at.abs_diff(ms) <= FIRST_BEAT_CUE_TOLERANCE_MS)
    }

    /// The median distance from each of Mixed In Key's beats to the nearest
    /// beat of this grid; `None` when either has no beats.
    fn offset_from(&self, mik_beats_ms: &[f64]) -> Option<f64> {
        let mut gaps: Vec<f64> = mik_beats_ms
            .iter()
            .filter_map(|&beat| {
                let at = self.beats_ms.partition_point(|&ms| f64::from(ms) < beat);
                [at.checked_sub(1), Some(at)]
                    .into_iter()
                    .flatten()
                    .filter_map(|i| self.beats_ms.get(i))
                    .map(|&ms| f64::from(ms) - beat)
                    .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            })
            .collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len() / 2).copied()
    }
}

/// One selected track, with what the import needs to know about it.
pub(crate) struct Source {
    pub track: String,
    /// `None` when Mixed In Key has no cues for the file.
    pub analysis: Option<Analysis>,
    pub grid: Grid,
}

/// What an import did, for the status line.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Tracks that were given cues.
    pub tracks: usize,
    /// Mixed In Key cues that became a hot cue, a memory cue or both.
    pub cues: usize,
    /// Skipped: the track has cues of its own (Keep Existing only).
    pub had_cues: usize,
    /// Skipped: Mixed In Key has no cues for the file.
    pub not_analysed: usize,
    /// Skipped: the track has no beat grid to line the cues up with.
    pub no_grid: usize,
}

/// Reads Mixed In Key's analyses of `paths` from its database at `database`,
/// read-only. A path it has no beats or cues for is absent from the result.
/// Paths match after Unicode NFC normalisation, as the two apps may store an
/// accented name in different forms.
pub(crate) fn read_analyses(database: &Path, paths: &[String]) -> rusqlite::Result<HashMap<String, Analysis>> {
    let connection = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let wanted: HashMap<String, &String> = paths.iter().map(|path| (path.nfc().collect(), path)).collect();
    let mut songs = connection.prepare("SELECT id, file_path FROM songs WHERE file_path IS NOT NULL")?;
    let found: Vec<(i64, String)> = songs
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
        .filter_map(|row| match row {
            Ok((id, file)) => wanted.get(&file.nfc().collect::<String>()).map(|path| Ok((id, (*path).clone()))),
            Err(error) => Some(Err(error)),
        })
        .collect::<rusqlite::Result<_>>()?;
    let mut beats = connection.prepare("SELECT beat_times FROM song_beats WHERE song_id = ?1")?;
    let mut cues = connection.prepare("SELECT time FROM cue_points WHERE song_id = ?1 ORDER BY time")?;
    let mut out = HashMap::new();
    for (id, path) in found {
        let blob: Vec<u8> = match beats.query_row([id], |row| row.get(0)) {
            Ok(blob) => blob,
            Err(rusqlite::Error::QueryReturnedNoRows) => continue,
            Err(error) => return Err(error),
        };
        let beats_ms: Vec<f64> = blob
            .chunks_exact(8)
            .filter_map(|bytes| <[u8; 8]>::try_from(bytes).ok())
            .map(|bytes| f64::from_le_bytes(bytes) * 1000.0)
            .collect();
        let cues_ms: Vec<f64> = cues
            .query_map([id], |row| row.get::<_, f64>(0))?
            .map(|time| time.map(|seconds| seconds * 1000.0))
            .collect::<rusqlite::Result<_>>()?;
        if !beats_ms.is_empty() && !cues_ms.is_empty() {
            out.insert(path, Analysis { beats_ms, cues_ms });
        }
    }
    Ok(out)
}

/// A live hot cue or memory cue (or loop of either).
fn is_cue(row: &CueRow) -> bool {
    row.hot_kind().is_some() || row.memory_entry().is_some()
}

fn is_loop(row: &CueRow) -> bool {
    let (start, end) = row.points();
    end > start
}

/// Whether the track has cues someone placed: anything beyond a single plain
/// cue on the first beat or the first downbeat.
fn has_own_cues(rows: &[CueRow], grid: &Grid) -> bool {
    let mut cues = rows.iter().filter(|row| is_cue(row));
    match (cues.next(), cues.next()) {
        (None, _) => false,
        (Some(only), None) => is_loop(only) || !grid.is_automatic_cue_at(only.points().0),
        (Some(_), Some(_)) => true,
    }
}

/// Imports one track's cues; how many of Mixed In Key's cues placed a row.
fn import_track(writer: &mut Writer, track: &str, analysis: &Analysis, offset_ms: f64, rows: &[CueRow]) -> Result<usize, DbError> {
    let mut hot: Vec<u32> = rows.iter().filter(|row| row.hot_kind().is_some()).map(|row| row.points().0).collect();
    let mut memory: Vec<u32> = rows.iter().filter_map(CueRow::memory_entry).map(|(_, start, _)| start).collect();
    let mut free = ('A'..='P').filter(|letter| !rows.iter().any(|row| row.hot_letter() == Some(*letter)));
    let near = |points: &[u32], ms: u32| points.iter().any(|&at| at.abs_diff(ms) <= CUE_TOLERANCE_MS);
    let mut placed = 0;
    for &cue in &analysis.cues_ms {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to u32's range first")]
        let ms = (cue + offset_ms).round().clamp(0.0, f64::from(u32::MAX)) as u32;
        let mut made = false;
        if !near(&hot, ms) {
            if let Some(kind) = free.next().and_then(Cue::kind_of_letter) {
                writer.add_cue(track, kind, ms)?;
                hot.push(ms);
                made = true;
            }
        }
        if memory.len() < MEMORY_LIMIT && !near(&memory, ms) {
            writer.add_cue(track, Cue::MEMORY, ms)?;
            memory.push(ms);
            made = true;
        }
        placed += usize::from(made);
    }
    Ok(placed)
}

/// Imports Mixed In Key's cues into `sources` as one edit: the batch to
/// record for Undo, and what happened to each track. A failure undoes every
/// track already done.
pub(crate) fn import(writer: &mut Writer, sources: &[Source], mode: Mode) -> Result<(Batch, Report), DbError> {
    let mut revisions = Vec::new();
    let mut report = Report::default();
    let result = sources.iter().try_for_each(|source| {
        let Some(analysis) = &source.analysis else {
            report.not_analysed += 1;
            return Ok(());
        };
        let Some(offset_ms) = source.grid.offset_from(&analysis.beats_ms) else {
            report.no_grid += 1;
            return Ok(());
        };
        let before = writer.cue_rows(&source.track)?;
        if mode == Mode::KeepExisting && has_own_cues(&before, &source.grid) {
            report.had_cues += 1;
            return Ok(());
        }
        let done = (|| {
            if mode == Mode::ReplaceExisting {
                for row in before.iter().filter(|row| is_cue(row) && !is_loop(row)) {
                    writer.delete_cue(row.id())?;
                }
            }
            let rows = writer.cue_rows(&source.track)?;
            import_track(writer, &source.track, analysis, offset_ms, &rows)
        })();
        let revision = CueRevision::between(&source.track, &before, &writer.cue_rows(&source.track)?);
        if !revision.is_empty() {
            revisions.push(revision);
        }
        let placed = done?;
        if placed > 0 {
            report.tracks += 1;
            report.cues += placed;
        }
        Ok(())
    });
    let batch = Batch::of_cues(revisions);
    if let Err(error) = result {
        batch.step(writer, true)?;
        return Err(error);
    }
    Ok((batch, report))
}

/// Each selected track's file, grid and Mixed In Key analysis.
fn sources(state: &AppState, tracks: &[String]) -> AppResult<Vec<Source>> {
    let database = dirs::home_dir()
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "The home folder, which holds Mixed In Key 12's database, could not be found."))?
        .join(MIK_DATABASE);
    if !database.is_file() {
        return Err(AppError::new(ErrorKind::NotFound, format!("Mixed In Key 12's database is not at {}.", database.display())));
    }
    let library = state.library()?;
    let paths: Vec<String> = tracks
        .iter()
        .map(|track| {
            library
                .row_of(track)
                .map(|row| library.folder_path.get(row as usize).to_owned())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, format!("Track {track} is not in the library.")))
        })
        .collect::<AppResult<_>>()?;
    let analyses = read_analyses(&database, &paths).map_err(|error| {
        AppError::new(ErrorKind::Malformed, "Mixed In Key 12's database could not be read.").with_detail(error.to_string())
    })?;
    tracks
        .iter()
        .zip(&paths)
        .map(|(track, path)| {
            let grid = crate::commands::analysis_dat(state, track)?
                .map(|dat| Grid::of(&crate::commands::read_beat_grid(&dat)))
                .unwrap_or_default();
            Ok(Source { track: track.clone(), analysis: analyses.get(path).cloned(), grid })
        })
        .collect()
}

#[tauri::command]
pub async fn import_mik_cues<R: tauri::Runtime>(
    app: tauri::AppHandle<R>, state: State<'_, Arc<AppState>>, tracks: Vec<String>, mode: Mode,
) -> AppResult<Report> {
    use crate::commands::{refresh_after_edit, Touched};
    let writing = Arc::clone(&state);
    let (report, generation) = blocking("import_mik_cues", move || {
        let sources = sources(&writing, &tracks)?;
        let _gate = writing.edit_gate.lock();
        writing.write_history_then(
            |writer| import(writer, &sources, mode),
            |db, (batch, report)| {
                if batch.is_empty() { return Ok((report, None)); }
                writing.edit_history.lock().record(LibraryEdit::CueTools(batch), mode.label());
                let generation = refresh_after_edit(&writing, db, Touched::Tracks)?;
                Ok((report, Some(generation)))
            },
        ).map_err(write_error)
    }).await?;
    if let Some(generation) = generation {
        let _ = tauri::Emitter::emit(&app, "library:changed", generation);
        announce_history(&app, &state);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use rbl_db::fixture::{self, track_id, Shape};

    struct Fixture {
        root: tempfile::TempDir,
        writer: Writer,
    }

    fn open() -> Fixture {
        let root = tempfile::tempdir().unwrap();
        let shape = Shape { tracks: 3, playlists: 0, history_sessions: 0, ..Shape::default() };
        let location = fixture::build(root.path(), shape).unwrap();
        let mut writer = Writer::open(location, root.path().join("backups")).unwrap();
        writer.disable_automatic_backups();
        Fixture { root, writer }
    }

    /// A 120 BPM grid from 1000 ms, its downbeat on the third beat.
    fn grid() -> Grid {
        Grid::of(&(0..64u32).map(|i| (1000 + i * 500, u8::try_from((i + 2) % 4 + 1).unwrap(), 12_000)).collect::<Vec<_>>())
    }

    /// Mixed In Key's view of the same music: every beat 50 ms early.
    fn analysis(cues_ms: &[f64]) -> Analysis {
        Analysis { beats_ms: (0..64).map(|i| 950.0 + f64::from(i) * 500.0).collect(), cues_ms: cues_ms.to_vec() }
    }

    fn source(track: &str, analysis: Option<Analysis>, grid: Grid) -> Source {
        Source { track: track.to_owned(), analysis, grid }
    }

    /// `(letter or None for memory, start, end)` of each live cue, sorted.
    fn cues(writer: &Writer, track: &str) -> Vec<(Option<char>, u32, u32)> {
        let mut out: Vec<_> = writer
            .cue_rows(track)
            .unwrap()
            .iter()
            .filter(|row| is_cue(row))
            .map(|row| (row.hot_letter(), row.points().0, row.points().1))
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn cues_land_where_mik_put_them_relative_to_the_grid_as_hot_and_memory_cues() {
        let mut f = open();
        let track = track_id(0);
        // On beats 3 and 9 of Mixed In Key's grid, and one 120 ms after a beat.
        let sources = [source(&track, Some(analysis(&[1950.0, 4950.0, 5070.0])), grid())];
        let (_, report) = import(&mut f.writer, &sources, Mode::KeepExisting).unwrap();
        assert_eq!(report, Report { tracks: 1, cues: 3, ..Report::default() });
        assert_eq!(cues(&f.writer, &track), [
            (None, 2000, 0), (None, 5000, 0), (None, 5120, 0),
            (Some('A'), 2000, 0), (Some('B'), 5000, 0), (Some('C'), 5120, 0),
        ]);
    }

    #[test]
    fn keep_existing_passes_over_placed_cues_but_not_an_automatic_one() {
        let mut f = open();
        let (placed, automatic_hot, automatic_memory) = (track_id(0), track_id(1), track_id(2));
        f.writer.add_cue(&placed, Cue::MEMORY, 3000).unwrap();
        // The first downbeat (2000), as rekordbox's 1.1 Bars sets a hot cue A.
        f.writer.add_cue(&automatic_hot, 1, 2000).unwrap();
        // The first beat, as rbxport's analysis sets a memory cue.
        f.writer.add_cue(&automatic_memory, Cue::MEMORY, 1000).unwrap();
        let mik = Some(analysis(&[1950.0, 4950.0]));
        let sources = [placed.as_str(), automatic_hot.as_str(), automatic_memory.as_str()]
            .map(|track| source(track, mik.clone(), grid()));
        let (_, report) = import(&mut f.writer, &sources, Mode::KeepExisting).unwrap();
        assert_eq!(report, Report { tracks: 2, cues: 4, had_cues: 1, ..Report::default() });
        assert_eq!(cues(&f.writer, &placed), [(None, 3000, 0)]);
        // The automatic hot cue stands for Mixed In Key's cue at the same place.
        assert_eq!(cues(&f.writer, &automatic_hot), [
            (None, 2000, 0), (None, 5000, 0), (Some('A'), 2000, 0), (Some('B'), 5000, 0),
        ]);
        assert_eq!(cues(&f.writer, &automatic_memory), [
            (None, 1000, 0), (None, 2000, 0), (None, 5000, 0), (Some('A'), 2000, 0), (Some('B'), 5000, 0),
        ]);
    }

    #[test]
    fn replace_existing_keeps_only_loops_and_undo_restores_every_cue() {
        let mut f = open();
        let track = track_id(0);
        f.writer.add_cue(&track, 1, 7000).unwrap();
        f.writer.add_cue(&track, Cue::MEMORY, 1000).unwrap();
        f.writer.add_beat_loop(&track, 2, 8000, 10_000, Some((4, 1))).unwrap();
        f.writer.add_beat_loop(&track, Cue::MEMORY, 12_000, 14_000, Some((4, 1))).unwrap();
        let before = cues(&f.writer, &track);
        let sources = [source(&track, Some(analysis(&[1950.0])), grid())];
        let (batch, report) = import(&mut f.writer, &sources, Mode::ReplaceExisting).unwrap();
        assert_eq!(report, Report { tracks: 1, cues: 1, ..Report::default() });
        // B is the kept hot loop's, so the one cue takes A, freed by the delete.
        assert_eq!(cues(&f.writer, &track), [
            (None, 2000, 0), (None, 12_000, 14_000), (Some('A'), 2000, 0), (Some('B'), 8000, 10_000),
        ]);

        let location = f.writer.library().location().clone();
        let db = rbl_db::Library::open(location.clone(), rbl_db::OpenMode::ReadOnly).unwrap();
        let state = AppState::with_backups(f.root.path().join("app-backups"));
        state.set_library(rbl_index::load(&db).unwrap().0, false, db.schema().db_version, 0, location);
        state.edit_history.lock().record(LibraryEdit::CueTools(batch), Mode::ReplaceExisting.label());
        crate::commands::step_history(&state, true).unwrap();
        assert_eq!(cues(&f.writer, &track), before);
    }

    #[test]
    fn tracks_without_mik_cues_or_a_grid_are_counted_and_left_alone() {
        let mut f = open();
        let sources = [
            source(&track_id(0), None, grid()),
            source(&track_id(1), Some(analysis(&[1950.0])), Grid::default()),
        ];
        let (batch, report) = import(&mut f.writer, &sources, Mode::ReplaceExisting).unwrap();
        assert!(batch.is_empty());
        assert_eq!(report, Report { not_analysed: 1, no_grid: 1, ..Report::default() });
    }

    #[test]
    fn mik_database_rows_are_read_by_path_whatever_its_unicode_form() {
        let root = tempfile::tempdir().unwrap();
        let database = root.path().join("store.mik12db");
        let connection = rusqlite::Connection::open(&database).unwrap();
        connection.execute_batch(
            "CREATE TABLE songs (id INTEGER PRIMARY KEY, file_path TEXT);
             CREATE TABLE song_beats (song_id INTEGER PRIMARY KEY, beat_times BLOB NOT NULL);
             CREATE TABLE cue_points (id INTEGER PRIMARY KEY, song_id INTEGER NOT NULL, time REAL NOT NULL);",
        ).unwrap();
        let decomposed: String = "/Music/Café.mp3".nfd().collect();
        let beats: Vec<u8> = [0.95_f64, 1.45].iter().flat_map(|s| s.to_le_bytes()).collect();
        connection.execute("INSERT INTO songs VALUES (1, ?1), (2, '/Music/Unanalysed.mp3')", [&decomposed]).unwrap();
        connection.execute("INSERT INTO song_beats VALUES (1, ?1)", [&beats]).unwrap();
        connection.execute_batch("INSERT INTO cue_points (song_id, time) VALUES (1, 1.45), (1, 0.95)").unwrap();
        drop(connection);

        let composed: String = "/Music/Café.mp3".nfc().collect();
        let paths = [composed.clone(), "/Music/Unanalysed.mp3".to_owned()];
        let read = read_analyses(&database, &paths).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[&composed], Analysis { beats_ms: vec![950.0, 1450.0], cues_ms: vec![950.0, 1450.0] });
    }
}
