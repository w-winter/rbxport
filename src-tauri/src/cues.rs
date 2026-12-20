//! Cue editing: adding, moving and deleting memory cues, hot cues and loops.

#[path = "cue_tools.rs"]
pub mod tools;
#[path = "mik_cues.rs"]
pub mod mik;

const MEMORY_LIMIT: usize = 10;
const CUE_TOLERANCE_MS: u32 = 20;

use std::sync::Arc;

use rbl_index::Cue;
use serde::Deserialize;
use tauri::State;

use rbl_db::write::{CueRevision, CueRow};

use crate::commands::{announce_history, blocking, write_error};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::state::{AppState, LibraryEdit};

/// Which slot a new cue goes in: `"memory"`, or `{ "hot": "A" }`.
///
/// Read from the wire as one or the other rather than a tagged enum, so the
/// frontend spells a memory cue as the one word rekordbox uses for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CueKind {
    Memory,
    /// A hot cue, by its letter `A` to `P`.
    Hot(char),
}

impl CueKind {
    /// The `djmdCue.Kind` this is stored as, or a refusal naming the letter.
    fn number(&self) -> AppResult<u8> {
        match self {
            Self::Memory => Ok(Cue::MEMORY),
            Self::Hot(letter) => Cue::kind_of_letter(*letter).ok_or_else(|| {
                AppError::new(ErrorKind::Malformed, format!("{letter:?} is not a hot cue slot rekordbox has"))
            }),
        }
    }
}

impl<'de> Deserialize<'de> for CueKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Word(String),
            Hot { hot: String },
        }
        match Wire::deserialize(deserializer)? {
            Wire::Word(word) if word == "memory" => Ok(Self::Memory),
            Wire::Word(word) => Err(serde::de::Error::custom(format!(
                "{word:?} is not a cue kind; use \"memory\" or {{ \"hot\": \"A\" }}"
            ))),
            Wire::Hot { hot } => {
                let mut letters = hot.chars();
                match (letters.next(), letters.next()) {
                    (Some(letter), None) => Ok(Self::Hot(letter)),
                    _ => Err(serde::de::Error::custom(format!("{hot:?} is not one hot cue letter"))),
                }
            }
        }
    }
}

/// One cue edit, as the writer applies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CueEdit {
    Add { track: String, kind: CueKind, position_ms: u32 },
    /// `beat_loop` is the Auto Beat Loop length as numerator and
    /// denominator, `(4, 1)` or `(1, 2)`; `None` when only In and Out are known.
    AddLoop { track: String, kind: CueKind, in_ms: u32, out_ms: u32, beat_loop: Option<(u16, u16)> },
    Move { cue: String, position_ms: u32 },
    /// A hot cue to another pad slot, the cues between the two shifting over.
    Slot { cue: String, kind: CueKind },
    Colour { cue: String, colour: Option<u8> },
    Comment { cue: String, comment: String },
    /// A memory loop set as, or cleared from being, its track's Active Loop.
    ActiveLoop { cue: String, on: bool },
    ClearDuplicateHot { track: String, letter: char, expected: Vec<String> },
    Delete { cue: String },
}

/// What an edit did: the cue it touched and the track whose cues to re-read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueChange {
    pub track: String,
    pub cue: String,
}

/// Applies one edit through an open writer.
///
/// Apart from the commands so it can be tested against a fixture in a tempdir
/// without a Tauri app: everything the commands add around this is the
/// blocking thread and the reload.
pub fn apply(writer: &mut rbl_db::write::Writer, edit: CueEdit) -> AppResult<CueChange> {
    match edit {
        CueEdit::Add { track, kind, position_ms } => {
            let cue = writer.add_cue(&track, kind.number()?, position_ms).map_err(write_error)?;
            Ok(CueChange { track, cue })
        }
        CueEdit::AddLoop { track, kind, in_ms, out_ms, beat_loop } => {
            let cue = writer
                .add_beat_loop(&track, kind.number()?, in_ms, out_ms, beat_loop)
                .map_err(write_error)?;
            Ok(CueChange { track, cue })
        }
        CueEdit::Move { cue, position_ms } => {
            let track = owner_of(writer, &cue)?;
            let changed = writer.move_cue(&cue, position_ms).map_err(write_error)?;
            if changed.rows == 0 {
                return Err(AppError::new(ErrorKind::NotFound, format!("no cue {cue}")));
            }
            Ok(CueChange { track, cue })
        }
        CueEdit::Slot { cue, kind } => {
            let track = owner_of(writer, &cue)?;
            let changed = writer.move_hot_cue(&cue, kind.number()?).map_err(write_error)?;
            if changed.rows == 0 {
                return Err(AppError::new(ErrorKind::NotFound, format!("no cue {cue}")));
            }
            Ok(CueChange { track, cue })
        }
        CueEdit::Colour { cue, colour } => {
            let track = owner_of(writer, &cue)?;
            let changed = writer.set_cue_colour(&cue, colour).map_err(write_error)?;
            if changed.rows == 0 {
                return Err(AppError::new(ErrorKind::NotFound, format!("no cue {cue}")));
            }
            Ok(CueChange { track, cue })
        }
        CueEdit::Comment { cue, comment } => {
            let track = owner_of(writer, &cue)?;
            let changed = writer.set_cue_comment(&cue, &comment).map_err(write_error)?;
            if changed.rows == 0 {
                return Err(AppError::new(ErrorKind::NotFound, format!("no cue {cue}")));
            }
            Ok(CueChange { track, cue })
        }
        CueEdit::ActiveLoop { cue, on } => {
            let track = owner_of(writer, &cue)?;
            // No rows is an Active Loop already set, or one not set being
            // cleared: the cue is there, so that is not a missing cue.
            writer.set_active_loop(&cue, on).map_err(write_error)?;
            Ok(CueChange { track, cue })
        }
        CueEdit::ClearDuplicateHot { track, letter, expected } => {
            clear_duplicate_hot(writer, track, letter, expected).map(|(change, _)| change)
        }
        CueEdit::Delete { cue } => {
            // Looked up before the delete: a deleted cue no longer reports an
            // owner, and the owner is whose cues the index has to re-read.
            let track = owner_of(writer, &cue)?;
            let changed = writer.delete_cue(&cue).map_err(write_error)?;
            if changed.rows == 0 {
                return Err(AppError::new(ErrorKind::NotFound, format!("no cue {cue}")));
            }
            Ok(CueChange { track, cue })
        }
    }
}

impl CueEdit {
    /// What Edit › Undo calls this edit: rekordbox's own name for the
    /// control that makes it where there is one (`Set Memory Cue`,
    /// `Set Hot Cue`), else what it does.
    fn label(&self) -> &'static str {
        match self {
            Self::Add { kind: CueKind::Memory, .. } => "Set Memory Cue",
            Self::Add { kind: CueKind::Hot(_), .. } => "Set Hot Cue",
            Self::AddLoop { .. } => "Set Loop",
            Self::Move { .. } => "Move Cue",
            Self::Slot { .. } => "Move Hot Cue",
            Self::Colour { .. } => "Cue Color",
            Self::Comment { .. } => "Cue Comment",
            Self::ActiveLoop { .. } => "Active Loop",
            Self::ClearDuplicateHot { .. } | Self::Delete { .. } => "Delete Cue",
        }
    }
}

enum MemoryAddition<'a> {
    Existing(&'a str),
    Full,
}

/// The normal MEMORY action's existing 20 ms duplicate policy and ten-row
/// limit, checked against committed rows rather than a delayed UI refresh.
fn memory_addition<'a>(before: &'a [CueRow], edit: &CueEdit) -> Option<MemoryAddition<'a>> {
    let (start, end) = match edit {
        CueEdit::Add { kind: CueKind::Memory, position_ms, .. } => (*position_ms, None),
        CueEdit::AddLoop { kind: CueKind::Memory, in_ms, out_ms, beat_loop, .. }
            if out_ms > in_ms && !beat_loop.is_some_and(|(n, d)| n == 0 || d == 0) => (*in_ms, Some(*out_ms)),
        _ => return None,
    };
    let mut count = 0_usize;
    let mut nearest: Option<(&str, u32)> = None;
    for (id, from, to) in before.iter().filter_map(CueRow::memory_entry) {
        count += 1;
        let distance = from.abs_diff(start);
        if distance > CUE_TOLERANCE_MS { continue }
        let out_distance = match end {
            Some(out) if to > from && to.abs_diff(out) <= CUE_TOLERANCE_MS => to.abs_diff(out),
            None if to <= from => 0,
            _ => continue,
        };
        let distance = distance + out_distance;
        if nearest.is_none_or(|(old, delta)| (distance, id) < (delta, old)) {
            nearest = Some((id, distance));
        }
    }
    nearest.map(|(id, _)| MemoryAddition::Existing(id))
        .or_else(|| (count >= MEMORY_LIMIT).then_some(MemoryAddition::Full))
}

/// [`apply`], with the rows it changed: the track's cue rows read before
/// and after through the same writer, which the caller holds under the edit
/// gate, so nothing else's change is mistaken for this edit's.
pub fn apply_recorded(writer: &mut rbl_db::write::Writer, edit: CueEdit) -> AppResult<(CueChange, CueRevision)> {
    let track = match &edit {
        CueEdit::Add { track, .. } | CueEdit::AddLoop { track, .. } => track.clone(),
        CueEdit::ClearDuplicateHot { track, letter, expected } => {
            return clear_duplicate_hot(writer, track.clone(), *letter, expected.clone());
        }
        CueEdit::Move { cue, .. }
        | CueEdit::Slot { cue, .. }
        | CueEdit::Colour { cue, .. }
        | CueEdit::Comment { cue, .. }
        | CueEdit::ActiveLoop { cue, .. }
        | CueEdit::Delete { cue } => owner_of(writer, cue)?,
    };
    let before = writer.cue_rows(&track).map_err(write_error)?;
    // The pad may still look empty while its prior write's cue refetch is
    // pending. A normal add never replaces an occupied hot slot. Explicit
    // moves/player persistence/imports retain their separate writer contracts.
    let hot = match &edit {
        CueEdit::Add { kind: CueKind::Hot(letter), .. } => Some(*letter),
        CueEdit::AddLoop { kind: CueKind::Hot(letter), in_ms, out_ms, beat_loop, .. }
            if out_ms > in_ms && !beat_loop.is_some_and(|(n, d)| n == 0 || d == 0) => Some(*letter),
        _ => None,
    };
    if let Some(letter) = hot {
        let kind = CueKind::Hot(letter).number()?;
        if before.iter().any(|row| row.hot_kind() == Some(kind)) {
            // Retain the writer's existing refusal for an orphan/deleted owner.
            let live: bool = writer.library().connection().query_row(
                "SELECT EXISTS(SELECT 1 FROM djmdContent WHERE ID = ?1 AND rb_local_deleted = 0)",
                [&track], |row| row.get(0),
            ).map_err(|error| write_error(error.into()))?;
            if live {
                return Err(AppError::new(ErrorKind::Conflict, format!("Hot Cue {letter} has been set since")));
            }
        }
    }
    if let Some(addition) = memory_addition(&before, &edit) {
        // A no-op must not waive add_cue's existing live-track requirement.
        // New additions retain the writer's normal owner check unchanged.
        let live: bool = writer.library().connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM djmdContent WHERE ID = ?1 AND rb_local_deleted = 0)",
            [&track], |row| row.get(0),
        ).map_err(|error| write_error(error.into()))?;
        if live {
            let cue = match addition {
                MemoryAddition::Existing(id) => id.to_owned(),
                MemoryAddition::Full => return Err(AppError::new(ErrorKind::Conflict,
                    "A track can have at most 10 memory cues or loops.")),
            };
            let revision = CueRevision::between(&track, &[], &[]);
            return Ok((CueChange { track, cue }, revision));
        }
    }
    let change = apply(writer, edit)?;
    let after = writer.cue_rows(&change.track).map_err(write_error)?;
    let revision = CueRevision::between(&change.track, &before, &after);
    Ok((change, revision))
}

fn clear_duplicate_hot(writer: &mut rbl_db::write::Writer, track: String, letter: char, expected: Vec<String>) -> AppResult<(CueChange, CueRevision)> {
    let kind = CueKind::Hot(letter).number()?;
    let cue = expected.first().cloned().ok_or_else(|| AppError::new(ErrorKind::Conflict, "the track's cues have changed since"))?;
    let revision = writer.clear_duplicate_hot_cue(&track, kind, expected).map_err(write_error)?;
    Ok((CueChange { track, cue }, revision))
}

fn owner_of(writer: &rbl_db::write::Writer, cue: &str) -> AppResult<String> {
    writer
        .cue_owner(cue)
        .map_err(write_error)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, format!("no cue {cue}")))
}

async fn edit_cues<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, Arc<AppState>>,
    name: &'static str,
    edit: CueEdit,
    options: tools::Options,
) -> AppResult<CueChange> {
    let library = state.library()?;
    let writing = Arc::clone(&state);
    let label = edit.label();
    let (change, generation) = blocking(name, move || {
        let state = writing;
        let _gate = state.edit_gate.lock();
        let (change, edit) = state.write_history_then(
            |writer| Ok(tools::automate(writer, edit, options)),
            |_, applied| Ok(applied),
        ).map_err(write_error)??;
        let metadata = matches!(edit, LibraryEdit::CueTools(_));
        if !edit.is_empty() { state.edit_history.lock().record(edit, label); }
        let db = state.open_read_only().map_err(write_error)?;
        rbl_index::reload_cues_of(&db, &library, &change.track)
            .map_err(|e| AppError::new(ErrorKind::Internal, e.to_string()))?;
        let generation = if metadata {
            Some(state.refresh_metadata(&db, std::slice::from_ref(&change.track), false).map_err(write_error)?)
        } else { None };
        Ok((change, generation))
    }).await?;
    if let Some(generation) = generation {
        let _ = tauri::Emitter::emit(&app, "library:changed", generation);
    } else {
        let _ = tauri::Emitter::emit(&app, "cues:changed", &change.track);
    }
    announce_history(&app, &state);
    Ok(change)
}

#[tauri::command]
pub async fn add_cue<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, Arc<AppState>>,
    track: String,
    kind: CueKind,
    position_ms: u32,
    options: tools::Options,
) -> AppResult<String> {
    edit_cues(app, state, "add_cue", CueEdit::Add { track, kind, position_ms }, options)
        .await
        .map(|change| change.cue)
}

/// Adds a loop: a cue with an out point. `beats` is the loop's length in
/// beats when the caller knows it — a whole number of beats, or one over a
/// whole number for the Auto Beat Loop's 1/2 to 1/64 — and left out when In
/// and Out are all there is, which is what most of the library's loops record.
#[allow(clippy::too_many_arguments, reason = "Tauri command arguments mirror the typed IPC contract")]
#[tauri::command]
pub async fn add_loop<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, Arc<AppState>>,
    track: String,
    kind: CueKind,
    in_ms: u32,
    out_ms: u32,
    beats: Option<f64>,
    options: tools::Options,
) -> AppResult<String> {
    let beat_loop = beats.map(beat_fraction).transpose()?;
    let edit = CueEdit::AddLoop { track, kind, in_ms, out_ms, beat_loop };
    edit_cues(app, state, "add_loop", edit, options).await.map(|change| change.cue)
}

/// A beat loop length as rekordbox's `StAutoBeatLoop` holds it: 4 beats is
/// `(4, 1)`, a quarter `(1, 4)`. [OBS static] rekordbox 7.2.19
/// `UiPlayer::getAutoBeatInfo` @0x102259ecc reads a numerator of 1 over 2 to
/// 64, or a whole number of beats over 1; nothing else is a length it sets.
fn beat_fraction(beats: f64) -> AppResult<(u16, u16)> {
    let whole = |value: f64| (value.fract() == 0.0 && (1.0..=f64::from(u16::MAX)).contains(&value)).then_some(value);
    let refused = || AppError::new(ErrorKind::Malformed, format!("{beats} is not a beat loop length rekordbox has"));
    if !beats.is_finite() || beats <= 0.0 {
        return Err(refused());
    }
    if beats >= 1.0 {
        // Checked as whole and in range just above, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        return whole(beats).map(|value| (value as u16, 1)).ok_or_else(refused);
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    whole(1.0 / beats).map(|value| (1, value as u16)).ok_or_else(refused)
}

#[tauri::command]
pub async fn move_cue<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, Arc<AppState>>,
    cue: String,
    position_ms: u32,
    options: tools::Options,
) -> AppResult<()> {
    edit_cues(app, state, "move_cue", CueEdit::Move { cue, position_ms }, options).await.map(|_| ())
}

/// Moves a hot cue to another pad slot, shifting the cues between the two by one.
#[tauri::command]
pub async fn move_hot_cue<R: tauri::Runtime>(
    app: tauri::AppHandle<R>, state: State<'_, Arc<AppState>>, cue: String, kind: CueKind, options: tools::Options,
) -> AppResult<()> {
    edit_cues(app, state, "move_hot_cue", CueEdit::Slot { cue, kind }, options).await.map(|_| ())
}

#[tauri::command]
pub async fn set_cue_colour<R: tauri::Runtime>(
    app: tauri::AppHandle<R>, state: State<'_, Arc<AppState>>, cue: String, colour: Option<u8>, options: tools::Options,
) -> AppResult<()> {
    edit_cues(app, state, "set_cue_colour", CueEdit::Colour { cue, colour }, options).await.map(|_| ())
}

#[tauri::command]
pub async fn set_cue_comment<R: tauri::Runtime>(
    app: tauri::AppHandle<R>, state: State<'_, Arc<AppState>>, cue: String, comment: String, options: tools::Options,
) -> AppResult<()> {
    edit_cues(app, state, "set_cue_comment", CueEdit::Comment { cue, comment }, options).await.map(|_| ())
}

/// Sets a memory loop as its track's Active Loop, or clears it: the MEMORY
/// panel's loop button, as rekordbox's is. Setting one clears the track's
/// previous Active Loop.
#[tauri::command]
pub async fn set_active_loop<R: tauri::Runtime>(
    app: tauri::AppHandle<R>, state: State<'_, Arc<AppState>>, cue: String, on: bool,
) -> AppResult<()> {
    edit_cues(app, state, "set_active_loop", CueEdit::ActiveLoop { cue, on }, tools::Options::default()).await.map(|_| ())
}

#[tauri::command]
pub async fn delete_cue<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, Arc<AppState>>,
    cue: String,
    options: tools::Options,
) -> AppResult<()> {
    edit_cues(app, state, "delete_cue", CueEdit::Delete { cue }, options).await.map(|_| ())
}

#[tauri::command]
pub async fn clear_duplicate_hot_cue<R: tauri::Runtime>(
    app: tauri::AppHandle<R>, state: State<'_, Arc<AppState>>, track: String, letter: char, expected: Vec<String>, options: tools::Options,
) -> AppResult<()> {
    let edit = CueEdit::ClearDuplicateHot { track, letter, expected };
    edit_cues(app, state, "clear_duplicate_hot_cue", edit, options).await.map(|_| ())
}

#[tauri::command]
pub async fn cue_tools<R: tauri::Runtime>(
    app: tauri::AppHandle<R>, state: State<'_, Arc<AppState>>, tracks: Vec<String>,
    tool: tools::Tool, sync_comments: bool,
) -> AppResult<usize> {
    use crate::commands::{refresh_after_edit, Touched};
    let writing = Arc::clone(&state);
    let (count, generation) = blocking("cue_tools", move || {
        let _gate = writing.edit_gate.lock();
        writing.write_history_then(
            |writer| tools::batch(writer, &tracks, tool, sync_comments),
            |db, (batch, count)| {
                if count == 0 { return Ok((0, None)); }
                writing.edit_history.lock().record(LibraryEdit::CueTools(batch), tool.label());
                let generation = refresh_after_edit(&writing, db, Touched::Tracks)?;
                Ok((count, Some(generation)))
            },
        ).map_err(write_error)
    }).await?;
    if let Some(generation) = generation {
        let _ = tauri::Emitter::emit(&app, "library:changed", generation);
        announce_history(&app, &state);
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    // Every test builds its own library in a tempdir, the way the writer's
    // own tests do. `RBXPORT_TEST` makes the writer refuse the real install
    // as well, and a fixture is never marked as one.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use rbl_db::fixture::{self, track_id, Shape};
    use rbl_db::write::Writer;
    use rbl_db::{Library as Db, OpenMode};

    struct Fixture {
        dir: tempfile::TempDir,
        writer: Writer,
        library: rbl_index::Library,
    }

    fn open() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let location = fixture::build(dir.path(), Shape::default()).expect("build the fixture");
        let writer = Writer::open(location.clone(), dir.path().join("backups")).expect("writer");
        let db = Db::open(location, OpenMode::ReadOnly).expect("read-only");
        let (library, _) = rbl_index::load(&db).expect("index");
        Fixture { dir, writer, library }
    }

    impl Fixture {
        /// What `edit_cues` does after `apply`, without the Tauri app.
        fn reload(&self, track: &str) {
            let db = Db::open(self.writer.library().location().clone(), OpenMode::ReadOnly).unwrap();
            rbl_index::reload_cues_of(&db, &self.library, track).unwrap();
        }

        fn cues(&self, track: &str) -> Vec<Cue> {
            self.library.cues_of(self.library.row_of(track).unwrap())
        }
    }

    fn kind(json: &str) -> Result<CueKind, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn the_kind_is_the_word_memory_or_a_hot_cue_letter() {
        assert_eq!(kind("\"memory\"").unwrap(), CueKind::Memory);
        assert_eq!(kind("{\"hot\":\"A\"}").unwrap(), CueKind::Hot('A'));
        assert_eq!(kind("{\"hot\":\"p\"}").unwrap(), CueKind::Hot('p'));
        assert!(kind("\"hot\"").is_err(), "a hot cue needs its letter");
        assert!(kind("{\"hot\":\"AB\"}").is_err());
        assert!(kind("{\"hot\":\"\"}").is_err());
        assert!(kind("3").is_err());
    }

    #[test]
    fn a_beat_loop_length_is_rekordbox_s_numerator_over_denominator() {
        assert_eq!(beat_fraction(4.0).unwrap(), (4, 1));
        assert_eq!(beat_fraction(512.0).unwrap(), (512, 1));
        assert_eq!(beat_fraction(1.0).unwrap(), (1, 1));
        assert_eq!(beat_fraction(0.5).unwrap(), (1, 2));
        assert_eq!(beat_fraction(1.0 / 64.0).unwrap(), (1, 64));
        for odd in [0.0, -4.0, 1.5, 0.3, f64::NAN, f64::INFINITY, 70_000.0] {
            assert_eq!(beat_fraction(odd).unwrap_err().kind, ErrorKind::Malformed, "{odd}");
        }
    }

    #[test]
    fn a_completed_memory_save_is_idempotent_before_the_client_refreshes() {
        let mut f = open();
        let track = track_id(1);
        let edit = CueEdit::AddLoop { track: track.clone(), kind: CueKind::Memory,
            in_ms: 30_000, out_ms: 32_000, beat_loop: Some((4, 1)) };
        let (first, revision) = apply_recorded(&mut f.writer, edit.clone()).unwrap();
        assert!(!revision.is_empty());
        let committed = f.writer.cue_rows(&track).unwrap();
        let (repeated, repeated_revision) = apply_recorded(&mut f.writer, edit).unwrap();
        assert_eq!(repeated.cue, first.cue, "a stale client receives the committed ID");
        assert!(repeated_revision.is_empty(), "nothing new to record in Undo");
        assert_eq!(f.writer.cue_rows(&track).unwrap(), committed);
        f.writer.undo_cue_revision(&revision).unwrap();
        f.reload(&track);
        assert!(f.cues(&track).is_empty(), "one Undo removes the one saved loop");
        f.writer.redo_cue_revision(&revision).unwrap();
        f.reload(&track);
        assert_eq!(f.cues(&track).len(), 1);
    }

    #[test]
    fn memory_additions_use_committed_point_loop_and_twenty_ms_rules() {
        let mut f = open();
        let track = track_id(1);
        let (saved_loop, _) = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 30_000,
            out_ms: 32_000, beat_loop: Some((4, 1)) }).unwrap();
        let (point, _) = apply_recorded(&mut f.writer, CueEdit::Add {
            track: track.clone(), kind: CueKind::Memory, position_ms: 30_000 }).unwrap();
        assert_ne!(point.cue, saved_loop.cue, "a point and loop may share their IN");
        for (edit, expected) in [
            (CueEdit::Add { track: track.clone(), kind: CueKind::Memory, position_ms: 30_020 }, point.cue),
            (CueEdit::AddLoop { track: track.clone(), kind: CueKind::Memory,
                in_ms: 30_020, out_ms: 32_020, beat_loop: Some((8, 1)) }, saved_loop.cue.clone()),
        ] {
            let (matched, revision) = apply_recorded(&mut f.writer, edit).unwrap();
            assert_eq!(matched.cue, expected);
            assert!(revision.is_empty());
        }
        apply_recorded(&mut f.writer, CueEdit::ActiveLoop { cue: saved_loop.cue.clone(), on: true }).unwrap();
        let active = f.writer.cue_rows(&track).unwrap();
        let (matched, revision) = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 30_000,
            out_ms: 32_000, beat_loop: None }).unwrap();
        assert_eq!(matched.cue, saved_loop.cue);
        assert!(revision.is_empty());
        assert_eq!(f.writer.cue_rows(&track).unwrap(), active, "active/colour/beat metadata is untouched");
        let (_, revision) = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 30_021,
            out_ms: 32_021, beat_loop: None }).unwrap();
        assert!(!revision.is_empty(), "21 ms remains a distinct loop");
    }

    #[test]
    fn a_stale_memory_view_cannot_write_an_eleventh_entry() {
        let mut f = open();
        let track = track_id(1);
        for index in 0..9 {
            apply(&mut f.writer, CueEdit::Add { track: track.clone(), kind: CueKind::Memory,
                position_ms: index * 1000 }).unwrap();
        }
        let (tenth, _) = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 30_000,
            out_ms: 32_000, beat_loop: Some((4, 1)) }).unwrap();
        // Kind 4 is also a memory entry, as a legacy Active Loop is read.
        f.writer.library().connection().execute("UPDATE djmdCue SET Kind = 4 WHERE ID = ?1", [&tenth.cue]).unwrap();
        let committed = f.writer.cue_rows(&track).unwrap();
        let error = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 40_000,
            out_ms: 42_000, beat_loop: Some((4, 1)) }).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Conflict);
        assert_eq!(error.message, "A track can have at most 10 memory cues or loops.");
        assert_eq!(f.writer.cue_rows(&track).unwrap(), committed);
        let point_error = apply_recorded(&mut f.writer, CueEdit::Add {
            track: track.clone(), kind: CueKind::Memory, position_ms: 99_000 }).unwrap_err();
        assert_eq!(point_error.kind, ErrorKind::Conflict);
        // Invalid input keeps the writer's existing refusal, even at capacity.
        let invalid = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 40_000,
            out_ms: 39_000, beat_loop: None }).unwrap_err();
        assert_eq!(invalid.kind, ErrorKind::ReadOnly);
        let (same, revision) = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 30_000,
            out_ms: 32_000, beat_loop: Some((4, 1)) }).unwrap();
        assert_eq!(same.cue, tenth.cue);
        assert!(revision.is_empty(), "a duplicate at the limit still creates nothing");
        apply_recorded(&mut f.writer, CueEdit::Add { track: track.clone(),
            kind: CueKind::Hot('A'), position_ms: 99_000 }).unwrap();
        apply_recorded(&mut f.writer, CueEdit::Delete { cue: tenth.cue }).unwrap();
        let (_, revision) = apply_recorded(&mut f.writer, CueEdit::AddLoop {
            track: track.clone(), kind: CueKind::Memory, in_ms: 40_000,
            out_ms: 42_000, beat_loop: Some((4, 1)) }).unwrap();
        assert!(!revision.is_empty(), "hot and deleted rows do not fill the memory list");
    }

    #[test]
    fn memory_plain_sentinels_match_the_current_cue_decoder() {
        use rusqlite::types::Value;
        let mut f = open();
        let track = track_id(1);
        let saved = apply(&mut f.writer, CueEdit::Add { track: track.clone(),
            kind: CueKind::Memory, position_ms: 30_000 }).unwrap();
        for (from, out, expected) in [
            (Value::Integer(30_000), Value::Integer(-1), 30_000),
            (Value::Integer(-1), Value::Integer(-1), 0),
            (Value::Null, Value::Null, 0),
            (Value::Integer(4_294_967_296), Value::Null, 0),
            (Value::Integer(30_000), Value::Integer(4_294_967_296), 30_000),
            (Value::Real(30_000.9), Value::Integer(-1), 30_000),
            (Value::Text("30000.9".into()), Value::Text("-1".into()), 30_000),
            (Value::Blob(vec![1]), Value::Blob(vec![2]), 0),
        ] {
            f.writer.library().connection().execute("UPDATE djmdCue SET InMsec = ?1, OutMsec = ?2 WHERE ID = ?3",
                (&from, &out, &saved.cue)).unwrap();
            f.reload(&track);
            assert_eq!(f.cues(&track)[0].position_ms, expected);
            assert_eq!(f.cues(&track)[0].out_ms, 0);
            let committed = f.writer.cue_rows(&track).unwrap();
            let (same, revision) = apply_recorded(&mut f.writer, CueEdit::Add {
                track: track.clone(), kind: CueKind::Memory, position_ms: expected }).unwrap();
            assert_eq!(same.cue, saved.cue);
            assert!(revision.is_empty());
            assert_eq!(f.writer.cue_rows(&track).unwrap(), committed, "canonical comparisons never rewrite the source fields");
        }
    }

    #[test]
    fn memory_noops_preserve_owner_checks_and_raw_write_contracts() {
        let mut f = open();
        let track = track_id(1);
        let edit = CueEdit::AddLoop { track: track.clone(), kind: CueKind::Memory,
            in_ms: 20_000, out_ms: 22_000, beat_loop: None };
        apply_recorded(&mut f.writer, edit.clone()).unwrap();
        // The raw writer/apply API retains its separate contract.
        apply(&mut f.writer, edit.clone()).unwrap();
        f.reload(&track);
        assert_eq!(f.cues(&track).len(), 2);
        f.writer.library().connection().execute("UPDATE djmdContent SET rb_local_deleted = 1 WHERE ID = ?1", [&track]).unwrap();
        let before = f.writer.cue_rows(&track).unwrap();
        let error = apply_recorded(&mut f.writer, edit).unwrap_err();
        assert_eq!(error.kind, ErrorKind::ReadOnly, "an orphan cue must not bypass add's live owner check");
        assert_eq!(f.writer.cue_rows(&track).unwrap(), before);
    }

    #[test]
    fn a_memory_loop_saved_from_an_auto_beat_loop_reloads_as_a_memory_loop() {
        // #411: MEMORY during an Auto Beat Loop of half a beat, then the
        // track's cues re-read as a reload would.
        let mut f = open();
        let track = track_id(1);
        let change = apply(
            &mut f.writer,
            CueEdit::AddLoop {
                track: track.clone(),
                kind: CueKind::Memory,
                in_ms: 20_000,
                out_ms: 20_250,
                beat_loop: Some((1, 2)),
            },
        )
        .unwrap();
        f.reload(&track);
        let cues = f.cues(&track);
        assert_eq!(cues.len(), 1);
        assert!(cues[0].is_memory());
        assert_eq!((cues[0].position_ms, cues[0].out_ms), (20_000, 20_250));
        let size: i64 = f
            .writer
            .library()
            .connection()
            .query_row("SELECT BeatLoopSize FROM djmdCue WHERE ID = ?1", [&change.cue], |r| r.get(0))
            .unwrap();
        assert_eq!(size, (1 << 16) | 2);
    }

    #[test]
    fn the_memory_loop_button_moves_the_active_loop_and_the_index_follows() {
        // #577: rekordbox's MEMORY row loop button turns a memory loop into
        // the track's Active Loop (Kind 4), the previous one back to 0.
        let mut f = open();
        let track = track_id(1);
        let add = |f: &mut Fixture, in_ms| {
            apply(
                &mut f.writer,
                CueEdit::AddLoop { track: track.clone(), kind: CueKind::Memory, in_ms, out_ms: in_ms + 1_875, beat_loop: Some((4, 1)) },
            )
            .unwrap()
            .cue
        };
        let first = add(&mut f, 10_000);
        let second = add(&mut f, 40_000);
        let active = |f: &Fixture| -> Vec<u32> {
            f.cues(&track).iter().filter(|c| c.is_active_loop()).map(|c| c.position_ms).collect()
        };

        let change = apply(&mut f.writer, CueEdit::ActiveLoop { cue: first.clone(), on: true }).unwrap();
        assert_eq!(change.track, track);
        f.reload(&track);
        assert_eq!(active(&f), [10_000]);
        assert!(f.cues(&track).iter().all(Cue::is_memory), "still both memory loops");

        apply(&mut f.writer, CueEdit::ActiveLoop { cue: second.clone(), on: true }).unwrap();
        f.reload(&track);
        assert_eq!(active(&f), [40_000]);

        // Clearing the one that is not set is not an error: the button and
        // the database already agree.
        apply(&mut f.writer, CueEdit::ActiveLoop { cue: first, on: false }).unwrap();
        apply(&mut f.writer, CueEdit::ActiveLoop { cue: second, on: false }).unwrap();
        f.reload(&track);
        assert_eq!(active(&f), [] as [u32; 0]);

        let missing = apply(&mut f.writer, CueEdit::ActiveLoop { cue: "424242".into(), on: true }).unwrap_err();
        assert_eq!(missing.kind, ErrorKind::NotFound);
    }

    #[test]
    fn a_letter_past_p_is_refused_as_malformed_not_written() {
        let mut f = open();
        let track = track_id(0);
        let err = apply(
            &mut f.writer,
            CueEdit::Add { track: track.clone(), kind: CueKind::Hot('Q'), position_ms: 1 },
        )
        .unwrap_err();
        assert_eq!(err.kind, ErrorKind::Malformed);
        f.reload(&track);
        assert_eq!(f.cues(&track), [] as [rbl_index::Cue; 0]);
    }

    #[test]
    fn a_memory_cue_is_added_moved_and_deleted_and_the_index_follows() {
        let mut f = open();
        let track = track_id(2);

        let added = apply(
            &mut f.writer,
            CueEdit::Add { track: track.clone(), kind: CueKind::Memory, position_ms: 30_000 },
        )
        .unwrap();
        assert_eq!(added.track, track);
        f.reload(&added.track);
        let cues = f.cues(&track);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].id.to_string(), added.cue);
        assert!(cues[0].is_memory());

        let moved = apply(
            &mut f.writer,
            CueEdit::Move { cue: added.cue.clone(), position_ms: 45_000 },
        )
        .unwrap();
        assert_eq!(moved.track, track, "the track is found from the cue alone");
        f.reload(&moved.track);
        assert_eq!(f.cues(&track)[0].position_ms, 45_000);

        let deleted = apply(&mut f.writer, CueEdit::Delete { cue: added.cue.clone() }).unwrap();
        assert_eq!(deleted.track, track);
        f.reload(&deleted.track);
        assert_eq!(f.cues(&track), [] as [rbl_index::Cue; 0]);
    }

    #[test]
    fn a_hot_cue_lands_in_its_slot_and_a_loop_keeps_its_end() {
        let mut f = open();
        let track = track_id(1);
        apply(
            &mut f.writer,
            CueEdit::Add { track: track.clone(), kind: CueKind::Hot('D'), position_ms: 5_000 },
        )
        .unwrap();
        apply(
            &mut f.writer,
            CueEdit::AddLoop {
                track: track.clone(),
                kind: CueKind::Memory,
                in_ms: 8_000,
                out_ms: 12_000,
                beat_loop: Some((8, 1)),
            },
        )
        .unwrap();
        f.reload(&track);
        let cues = f.cues(&track);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].hot_letter(), Some('D'));
        assert_eq!(cues[0].out_ms, 0);
        assert!(cues[1].is_memory());
        assert_eq!((cues[1].position_ms, cues[1].out_ms), (8_000, 12_000));
    }

    #[test]
    fn a_saved_hot_loop_survives_reload_without_changing_a_plain_hot_cue() {
        // #491: an empty hot pad pressed during a playing loop sends AddLoop.
        // The same track must still expose both ends when cues are reloaded.
        let mut f = open();
        let track = track_id(1);
        let looped = apply(
            &mut f.writer,
            CueEdit::AddLoop {
                track: track.clone(),
                kind: CueKind::Hot('C'),
                in_ms: 8_000,
                out_ms: 12_000,
                beat_loop: Some((8, 1)),
            },
        )
        .unwrap();
        apply(
            &mut f.writer,
            CueEdit::Add { track: track.clone(), kind: CueKind::Hot('D'), position_ms: 15_000 },
        )
        .unwrap();

        let stored: (i64, i64, i64, i64) = f.writer.library().connection().query_row(
            "SELECT Kind, InMsec, OutMsec, BeatLoopSize FROM djmdCue WHERE ID = ?1",
            [&looped.cue],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).unwrap();
        assert_eq!(stored, (3, 8_000, 12_000, (8 << 16) | 1));

        f.reload(&track);
        let cues = f.cues(&track);
        assert_eq!(cues.len(), 2);
        assert_eq!((cues[0].hot_letter(), cues[0].position_ms, cues[0].out_ms), (Some('C'), 8_000, 12_000));
        assert_eq!((cues[1].hot_letter(), cues[1].position_ms, cues[1].out_ms), (Some('D'), 15_000, 0));

        // Rebuild the index as an app restart would, using the disposable DB.
        let db = Db::open(f.writer.library().location().clone(), OpenMode::ReadOnly).unwrap();
        let (reopened, _) = rbl_index::load(&db).unwrap();
        let cues = reopened.cues_of(reopened.row_of(&track).unwrap());
        assert_eq!((cues[0].hot_letter(), cues[0].position_ms, cues[0].out_ms), (Some('C'), 8_000, 12_000));
        assert_eq!((cues[1].hot_letter(), cues[1].position_ms, cues[1].out_ms), (Some('D'), 15_000, 0));
    }

    #[test]
    fn the_browser_row_s_letters_follow_a_hot_cue_edit_without_a_reload() {
        // What `fetch_rows` hands the browser after an edit: the same
        // `rows_to_dto` over the same index, with only the track re-read.
        use crate::state::rows_to_dto;
        let mut f = open();
        let track = track_id(1);
        let row = f.library.row_of(&track).unwrap();
        let letters = |f: &Fixture| {
            rows_to_dto(&f.library, &[row], 0).remove(0).hot_cues.iter().map(|c| c.0).collect::<String>()
        };
        assert_eq!(letters(&f), "");

        let d = apply(
            &mut f.writer,
            CueEdit::Add { track: track.clone(), kind: CueKind::Hot('D'), position_ms: 9_000 },
        )
        .unwrap();
        apply(
            &mut f.writer,
            CueEdit::Add { track: track.clone(), kind: CueKind::Hot('A'), position_ms: 20_000 },
        )
        .unwrap();
        apply(
            &mut f.writer,
            CueEdit::Add { track: track.clone(), kind: CueKind::Memory, position_ms: 1_000 },
        )
        .unwrap();
        f.reload(&track);
        assert_eq!(letters(&f), "AD", "letter order, and the memory cue is not a letter");

        apply(&mut f.writer, CueEdit::Delete { cue: d.cue }).unwrap();
        f.reload(&track);
        assert_eq!(letters(&f), "A");
    }

    #[test]
    fn a_loop_that_ends_before_it_starts_is_refused_as_read_only() {
        // The writer's refusals all map onto `ReadOnly`, which is what the
        // interface shows in the status bar; nothing is written.
        let mut f = open();
        let track = track_id(1);
        let err = apply(
            &mut f.writer,
            CueEdit::AddLoop { track: track.clone(), kind: CueKind::Memory, in_ms: 9_000, out_ms: 9_000, beat_loop: None },
        )
        .unwrap_err();
        assert_eq!(err.kind, ErrorKind::ReadOnly);
        f.reload(&track);
        assert_eq!(f.cues(&track), [] as [rbl_index::Cue; 0]);
    }

    #[test]
    fn a_cue_that_is_not_there_is_not_found_rather_than_silently_done() {
        let mut f = open();
        let err = apply(&mut f.writer, CueEdit::Delete { cue: "404".to_owned() }).unwrap_err();
        assert_eq!(err.kind, ErrorKind::NotFound);
        let err = apply(&mut f.writer, CueEdit::Move { cue: "404".to_owned(), position_ms: 1 }).unwrap_err();
        assert_eq!(err.kind, ErrorKind::NotFound);
        // Deleting twice: the second time the cue has no owner to report.
        let track = track_id(0);
        let added = apply(
            &mut f.writer,
            CueEdit::Add { track, kind: CueKind::Memory, position_ms: 1 },
        )
        .unwrap();
        apply(&mut f.writer, CueEdit::Delete { cue: added.cue.clone() }).unwrap();
        let err = apply(&mut f.writer, CueEdit::Delete { cue: added.cue }).unwrap_err();
        assert_eq!(err.kind, ErrorKind::NotFound);
    }

    #[test]
    fn a_track_that_is_not_there_is_refused() {
        let mut f = open();
        let err = apply(
            &mut f.writer,
            CueEdit::Add { track: "no-such-track".to_owned(), kind: CueKind::Memory, position_ms: 1 },
        )
        .unwrap_err();
        assert_eq!(err.kind, ErrorKind::ReadOnly);
    }

    #[test]
    fn device_and_loose_file_ids_cannot_write_collection_cues() {
        let mut f = open();
        let audio = f.dir.path().join("loose.wav");
        // A disposable PCM WAV exists, but is not a collection content ID.
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&38_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&44_100_u32.to_le_bytes());
        wav.extend_from_slice(&88_200_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&2_u32.to_le_bytes());
        wav.extend_from_slice(&0_i16.to_le_bytes());
        std::fs::write(&audio, wav).unwrap();
        let file = format!("file:{}", audio.display());
        let snapshot = |writer: &Writer| writer.library().connection().query_row(
            "SELECT (SELECT COUNT(*) FROM djmdCue), (SELECT MAX(rb_local_usn) FROM djmdContent)",
            [], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, i64>(1)?))).unwrap();
        let before = snapshot(&f.writer);
        for edit in [
            CueEdit::Add { track: file.clone(), kind: CueKind::Hot('A'), position_ms: 100 },
            CueEdit::AddLoop { track: file.clone(), kind: CueKind::Memory, in_ms: 100, out_ms: 500, beat_loop: None },
        ] {
            let refused = apply(&mut f.writer, edit).unwrap_err();
            assert_eq!(refused.kind, ErrorKind::ReadOnly);
            assert!(refused.message.contains(&file));
            assert_eq!(snapshot(&f.writer), before);
        }
    }
}

#[cfg(test)]
#[path = "cue_hot_slots_tests.rs"]
mod hot_slots_tests;
