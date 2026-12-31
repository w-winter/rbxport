#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{apply, apply_recorded, CueEdit, CueKind};
use crate::error::ErrorKind;
use crate::state::{AppState, LibraryEdit};
use rbl_db::fixture::{self, track_id, Shape};
use rbl_db::write::{PlayerCue, Writer};
use rbl_db::{Library, OpenMode};
use std::sync::{Arc, Barrier};

struct Fixture {
    root: tempfile::TempDir,
    writer: Writer,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let location = fixture::build(
            root.path(),
            Shape {
                tracks: 2,
                playlists: 0,
                history_sessions: 0,
                ..Shape::default()
            },
        )
        .unwrap();
        let mut writer = Writer::open(location, root.path().join("backups")).unwrap();
        writer.disable_automatic_backups();
        Self { root, writer }
    }
}
fn addition(track: &str, letter: char, looped: bool) -> CueEdit {
    if looped {
        CueEdit::AddLoop {
            track: track.into(),
            kind: CueKind::Hot(letter),
            in_ms: 1000,
            out_ms: 3000,
            beat_loop: Some((4, 1)),
        }
    } else {
        CueEdit::Add {
            track: track.into(),
            kind: CueKind::Hot(letter),
            position_ms: 2000,
        }
    }
}

#[test]
fn occupied_hot_slots_refuse_point_and_loop_adds_without_rows_or_undo_changes() {
    let mut fixture = Fixture::new();
    let track = track_id(0);
    for (letter, first_loop, next_loop) in [
        ('A', false, false),
        ('D', false, true),
        ('H', true, false),
        ('P', true, true),
    ] {
        let (_, revision) =
            apply_recorded(&mut fixture.writer, addition(&track, letter, first_loop)).unwrap();
        let before = fixture.writer.cue_rows(&track).unwrap();
        let changes = fixture.writer.library().connection().total_changes();
        let refused =
            apply_recorded(&mut fixture.writer, addition(&track, letter, next_loop)).unwrap_err();
        assert_eq!(refused.kind, ErrorKind::Conflict);
        assert_eq!(
            refused.message,
            format!("Hot Cue {letter} has been set since")
        );
        assert_eq!(fixture.writer.cue_rows(&track).unwrap(), before);
        assert_eq!(
            fixture.writer.library().connection().total_changes(),
            changes
        );
        // The refusal leaves the accepted edit's original revision usable.
        fixture.writer.undo_cue_revision(&revision).unwrap();
        fixture.writer.redo_cue_revision(&revision).unwrap();
    }
}

#[test]
fn freed_hot_slots_other_slots_and_original_validation_remain_available() {
    let mut fixture = Fixture::new();
    let track = track_id(0);
    let (first, _) = apply_recorded(&mut fixture.writer, addition(&track, 'A', false)).unwrap();
    apply_recorded(&mut fixture.writer, CueEdit::Delete { cue: first.cue }).unwrap();
    apply_recorded(&mut fixture.writer, addition(&track, 'A', true)).unwrap();
    apply_recorded(&mut fixture.writer, addition(&track, 'B', false)).unwrap();
    let before = fixture.writer.cue_rows(&track).unwrap();
    for edit in [
        CueEdit::AddLoop {
            track: track.clone(),
            kind: CueKind::Hot('A'),
            in_ms: 1000,
            out_ms: 1000,
            beat_loop: None,
        },
        CueEdit::AddLoop {
            track: track.clone(),
            kind: CueKind::Hot('A'),
            in_ms: 1000,
            out_ms: 3000,
            beat_loop: Some((0, 1)),
        },
    ] {
        assert_eq!(
            apply_recorded(&mut fixture.writer, edit).unwrap_err().kind,
            ErrorKind::ReadOnly
        );
        assert_eq!(fixture.writer.cue_rows(&track).unwrap(), before);
    }
    assert_eq!(
        apply_recorded(&mut fixture.writer, addition(&track, 'Q', false))
            .unwrap_err()
            .kind,
        ErrorKind::Malformed
    );
    fixture
        .writer
        .library()
        .connection()
        .execute(
            "UPDATE djmdContent SET rb_local_deleted = 1 WHERE ID = ?1",
            [&track],
        )
        .unwrap();
    let refused = apply_recorded(&mut fixture.writer, addition(&track, 'A', false)).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::ReadOnly);
    assert!(refused.message.contains("no track"));
    assert_eq!(fixture.writer.cue_rows(&track).unwrap(), before);
}

#[test]
fn canonical_hot_kinds_are_guarded_but_raw_and_explicit_player_persistence_are_unchanged() {
    let mut fixture = Fixture::new();
    let track = track_id(0);
    let first = apply(&mut fixture.writer, addition(&track, 'A', true)).unwrap();
    fixture.writer.set_cue_colour(&first.cue, Some(15)).unwrap();
    fixture
        .writer
        .set_cue_comment(&first.cue, "retained hot loop")
        .unwrap();
    // The index truncates a numeric REAL Kind to u8, so 1.75 still displays A.
    fixture
        .writer
        .library()
        .connection()
        .execute("UPDATE djmdCue SET Kind = 1.75 WHERE ID = ?1", [&first.cue])
        .unwrap();
    let db = Library::open(
        fixture.writer.library().location().clone(),
        OpenMode::ReadOnly,
    )
    .unwrap();
    let (index, _) = rbl_index::load(&db).unwrap();
    let cues = index.cues_of(index.row_of(&track).unwrap());
    assert_eq!(cues.first().unwrap().hot_letter(), Some('A'));
    let before = fixture.writer.cue_rows(&track).unwrap();
    assert_eq!(
        apply_recorded(&mut fixture.writer, addition(&track, 'A', false))
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    assert_eq!(fixture.writer.cue_rows(&track).unwrap(), before);
    // Raw import/conversion helpers keep their existing caller-owned contract.
    fixture
        .writer
        .library()
        .connection()
        .execute("UPDATE djmdCue SET Kind = 1 WHERE ID = ?1", [&first.cue])
        .unwrap();
    apply(&mut fixture.writer, addition(&track, 'A', false)).unwrap();
    let duplicates = fixture.writer.cue_rows(&track).unwrap();
    assert_eq!(
        duplicates
            .iter()
            .filter(|row| row.hot_kind() == Some(1))
            .count(),
        2
    );
    assert_eq!(
        apply_recorded(&mut fixture.writer, addition(&track, 'A', true))
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    assert_eq!(
        fixture.writer.cue_rows(&track).unwrap(),
        duplicates,
        "no migration or implicit cleanup of old duplicates"
    );
    // The explicit player persist mode still replaces its occupied slot.
    let replacement = fixture
        .writer
        .save_player_cue(
            &track,
            &PlayerCue {
                kind: 1,
                in_ms: 9000,
                color_table_index: 36,
                comment: "explicit replacement".into(),
                ..PlayerCue::default()
            },
        )
        .unwrap();
    let rows = fixture.writer.cue_rows(&track).unwrap();
    assert_eq!(
        rows.iter().filter(|row| row.hot_kind() == Some(1)).count(),
        1
    );
    let current: (String, i64, String) = fixture.writer.library().connection().query_row(
        "SELECT ID, InMsec, Comment FROM djmdCue WHERE ContentID = ?1 AND Kind = 1 AND rb_local_deleted = 0",
        [&track], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap();
    assert_eq!(current, (replacement, 9000, "explicit replacement".into()));
}

#[test]
fn competing_normal_hot_adds_use_the_existing_edit_gate_and_record_one_undo_entry() {
    let fixture = Fixture::new();
    let location = fixture.writer.library().location().clone();
    let db = Library::open(location.clone(), OpenMode::ReadOnly).unwrap();
    let (library, _) = rbl_index::load(&db).unwrap();
    let state = Arc::new(AppState::with_backups(
        fixture.root.path().join("app-backups"),
    ));
    state.set_library(library, false, db.schema().db_version, 0, location);
    let barrier = Arc::new(Barrier::new(3));
    let mut workers = Vec::new();
    for looped in [false, true] {
        let state = Arc::clone(&state);
        let barrier = Arc::clone(&barrier);
        workers.push(std::thread::spawn(move || {
            barrier.wait();
            // Same gate/write/history boundary as the normal edit_cues action.
            let _gate = state.edit_gate.lock();
            let result = state
                .write_history_then(
                    |writer| Ok(apply_recorded(writer, addition(&track_id(0), 'E', looped))),
                    |_, applied| Ok(applied),
                )
                .unwrap();
            result.map(|(change, revision)| {
                state
                    .edit_history
                    .lock()
                    .record(LibraryEdit::Cues(revision), "Set Hot Cue");
                change
            })
        }));
    }
    barrier.wait();
    let results: Vec<_> = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .find_map(|result| result.as_ref().err())
            .unwrap()
            .kind,
        ErrorKind::Conflict
    );
    assert_eq!(state.edit_history.lock().undo.len(), 1);
    assert_eq!(
        fixture
            .writer
            .cue_rows(&track_id(0))
            .unwrap()
            .iter()
            .filter(|row| row.hot_kind() == Some(6))
            .count(),
        1
    );
}

#[test]
fn existing_duplicate_hot_rows_keep_the_generic_exact_id_clear_contract() {
    let mut fixture = Fixture::new();
    let track = track_id(0);
    let first = apply(
        &mut fixture.writer,
        CueEdit::Add {
            track: track.clone(),
            kind: CueKind::Hot('E'),
            position_ms: 1000,
        },
    )
    .unwrap();
    let second = apply(
        &mut fixture.writer,
        CueEdit::Add {
            track: track.clone(),
            kind: CueKind::Hot('E'),
            position_ms: 2000,
        },
    )
    .unwrap();
    let (_, deletion) =
        apply_recorded(&mut fixture.writer, CueEdit::Delete { cue: first.cue }).unwrap();
    let remaining: Vec<String> = fixture
        .writer
        .library()
        .connection()
        .prepare(
            "SELECT ID FROM djmdCue WHERE ContentID = ?1 AND Kind = 6 AND rb_local_deleted = 0",
        )
        .unwrap()
        .query_map([&track], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(remaining, vec![second.cue]);
    assert_eq!(
        fixture
            .writer
            .cue_rows(&track)
            .unwrap()
            .iter()
            .filter(|row| row.hot_kind() == Some(6))
            .count(),
        1
    );
    // No migration: the existing history guard refuses to restore a second
    // occupant while E remains set. Slot-wide legacy clear is separate work.
    let before_undo = fixture.writer.cue_rows(&track).unwrap();
    let changes = fixture.writer.library().connection().total_changes();
    let refused = fixture.writer.undo_cue_revision(&deletion).unwrap_err();
    assert!(matches!(refused, rbl_db::DbError::Conflict(ref reason)
        if reason == "Hot Cue E has been set since"));
    assert_eq!(fixture.writer.cue_rows(&track).unwrap(), before_undo);
    assert_eq!(
        fixture.writer.library().connection().total_changes(),
        changes
    );
}

#[test]
fn clearing_a_duplicate_imported_hot_slot_is_atomic_and_undoable() {
    let mut fixture = Fixture::new();
    let track = track_id(0);
    let other = track_id(1);
    let entry = |hot_cue, time_ms, loop_time_ms, comment: &str| rbl_anlz::CueEntry {
        hot_cue,
        active_loop: false,
        kind: if loop_time_ms > 0 { 2 } else { 1 },
        time_ms,
        loop_time_ms,
        color_id: 0,
        comment: Some(comment.to_owned()),
        color_code: Some(15),
        rgb: None,
    };
    fixture.writer.import_usb_cues(&track, &[
        entry(5, 1_000, 0, "first E"),
        entry(5, 2_000, 3_000, "second E, a loop"),
        entry(6, 4_000, 0, "another slot"),
        entry(0, 5_000, 0, "memory"),
    ], 0).unwrap();
    apply(&mut fixture.writer, addition(&other, 'E', false)).unwrap();
    let slot = |writer: &Writer| -> Vec<String> {
        writer.library().connection().prepare(
            "SELECT ID FROM djmdCue WHERE ContentID = ?1 AND Kind = 6 AND rb_local_deleted = 0 ORDER BY InMsec",
        ).unwrap().query_map([&track], |row| row.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
    };
    let expected = slot(&fixture.writer);
    assert_eq!(expected.len(), 2);
    let before = fixture.writer.cue_rows(&track).unwrap();
    let other_before = fixture.writer.cue_rows(&other).unwrap();
    let clear = |expected| CueEdit::ClearDuplicateHot { track: track.clone(), letter: 'E', expected };
    let changes = fixture.writer.library().connection().total_changes();
    let stale = vec![expected[0].clone(), "not-the-second-cue".into()];
    assert_eq!(apply_recorded(&mut fixture.writer, clear(stale)).unwrap_err().kind, ErrorKind::Conflict);
    assert_eq!(fixture.writer.library().connection().total_changes(), changes);
    assert_eq!(fixture.writer.cue_rows(&track).unwrap(), before);

    let (_, revision) = apply_recorded(&mut fixture.writer, clear(expected.clone())).unwrap();
    assert_eq!(slot(&fixture.writer).len(), 0);
    let after = fixture.writer.cue_rows(&track).unwrap();
    assert_eq!(after.iter().zip(&before).filter(|(row, old)| row != old).count(), 2);
    assert_eq!(fixture.writer.cue_rows(&other).unwrap(), other_before);
    fixture.writer.undo_cue_revision(&revision).unwrap();
    assert_eq!(slot(&fixture.writer), expected);
    assert_eq!(fixture.writer.cue_rows(&track).unwrap(), before);
    fixture.writer.redo_cue_revision(&revision).unwrap();
    assert_eq!(fixture.writer.cue_rows(&track).unwrap(), after);

    let replacement = apply(&mut fixture.writer, addition(&track, 'E', false)).unwrap();
    // A legacy numeric Kind can also occupy E in the index and must stop Undo.
    fixture.writer.library().connection().execute(
        "UPDATE djmdCue SET Kind = 6.75 WHERE ID = ?1", [&replacement.cue],
    ).unwrap();
    let with_replacement = fixture.writer.cue_rows(&track).unwrap();
    let refused = fixture.writer.undo_cue_revision(&revision).unwrap_err();
    assert!(matches!(refused, rbl_db::DbError::Conflict(ref reason) if reason == "Hot Cue E has been set since"));
    assert_eq!(fixture.writer.cue_rows(&track).unwrap(), with_replacement);
}

#[test]
fn cue_tools_copy_once_and_undo_both_tracks_together() {
    use super::tools::{batch, Tool};
    let mut f = Fixture::new();
    let w = &mut f.writer;
    let tracks = [track_id(0), track_id(1)];
    for id in &tracks {
        let hot = apply(w, addition(id, 'B', true)).unwrap();
        w.set_cue_comment(&hot.cue, "break").unwrap();
        w.add_cue(id, 0, 9000).unwrap();
    }
    let (edit, count) = batch(w, &tracks, Tool::CopyHotToMemory, false).unwrap();
    assert_eq!(count, 2);
    assert!(batch(w, &tracks, Tool::CopyHotToMemory, false).unwrap().0.is_empty());
    let location = w.library().location().clone();
    let db = Library::open(location.clone(), OpenMode::ReadOnly).unwrap();
    let state = AppState::with_backups(f.root.path().join("app-backups"));
    state.set_library(rbl_index::load(&db).unwrap().0, false, db.schema().db_version, 0, location);
    state.edit_history.lock().record(LibraryEdit::CueTools(edit), "Copy Hot Cues to Memory Cues");
    crate::commands::step_history(&state, true).unwrap();
    for id in &tracks {
        assert_eq!(w.cue_rows(id).unwrap().iter().filter_map(|row| row.memory_entry()).count(), 1);
    }
    crate::commands::step_history(&state, false).unwrap();
    for id in &tracks {
        let rows = w.cue_rows(id).unwrap();
        let copied = rows.iter().find(|row| row.memory_entry().is_some_and(|(_, start, end)| (start, end) == (1000, 3000))).unwrap();
        assert_eq!(copied.note(), "break");
    }
    batch(w, &tracks, Tool::CopyMemoryToHot, false).unwrap();
    assert!(batch(w, &tracks, Tool::CopyMemoryToHot, false).unwrap().0.is_empty());
    for id in &tracks {
        let rows = w.cue_rows(id).unwrap();
        assert_eq!(rows.iter().filter_map(rbl_db::write::CueRow::hot_kind).count(), 2);
        assert!(rows.iter().any(|r| r.hot_kind() == Some(1) && r.points().0 == 9000));
    }
}

#[test]
fn automatic_memory_is_independent_and_comments_follow_only_hot_edits() {
    use super::tools::{automate, batch, Options, Tool};
    let mut f = Fixture::new();
    let w = &mut f.writer;
    let track = track_id(0);
    let comment = |w: &Writer| w.library().connection().query_row(
        "SELECT Commnt FROM djmdContent WHERE ID = ?1", [&track], |r| r.get::<_, String>(0)
    ).unwrap();
    let edit = |w: &mut Writer, action| automate(w, action, Options { auto_memory: true, sync_comments: true }).unwrap().0.cue;
    w.set_comment(&track, "previous").unwrap();
    let b = edit(w, addition(&track, 'B', true));
    let a = edit(w, addition(&track, 'A', false));
    let name = |w: &mut Writer, id: &str, note: &str| {
        edit(w, CueEdit::Comment { cue: id.into(), comment: note.into() });
    };
    name(w, &b, "drop");
    name(w, &a, "intro");
    assert_eq!(comment(w), "A: intro, B: drop");
    edit(w, CueEdit::Slot { cue: a.clone(), kind: CueKind::Hot('B') });
    assert_eq!(comment(w), "A: drop, B: intro");
    name(w, &a, "Cue 2");
    assert_eq!(comment(w), "A: drop");
    edit(w, CueEdit::Delete { cue: b });
    let rows = w.cue_rows(&track).unwrap();
    let memory: Vec<_> = rows.iter().filter_map(|r| r.memory_entry()).collect();
    assert_eq!(memory.len(), 2);
    // No hot cue has a name now, so a comment of the user's own stays put.
    w.set_comment(&track, "my notes").unwrap();
    name(w, &a, "Cue 9");
    assert_eq!(comment(w), "my notes");
    name(w, memory.first().unwrap().0, "memory");
    assert_eq!(comment(w), "my notes");
    let (unchanged, count) = batch(w, std::slice::from_ref(&track), Tool::ReplaceCueComments, false).unwrap();
    assert!(unchanged.is_empty());
    assert_eq!(count, 0);
    assert_eq!(comment(w), "my notes");
}

#[test]
fn a_synced_memory_cue_follows_its_hot_cues_name_colour_and_moves_and_outlives_it() {
    use super::tools::{automate, Options};
    let mut f = Fixture::new();
    let w = &mut f.writer;
    let track = track_id(0);
    let on = Options { auto_memory: true, sync_comments: false };
    let hot = automate(w, addition(&track, 'A', false), on).unwrap().0.cue;
    // A memory loop from the same place is not the plain hot cue's memory cue.
    w.add_beat_loop(&track, 0, 2000, 4000, Some((4, 1))).unwrap();
    let memory = |w: &Writer| {
        let mut rows: Vec<_> = w.cue_rows(&track).unwrap().into_iter()
            .filter_map(|row| row.memory_entry().map(|(_, start, end)| (start, end, row.note().to_owned(), row.memory_colour())))
            .collect();
        rows.sort_by_key(|row| (row.0, row.1));
        rows
    };
    automate(w, CueEdit::Comment { cue: hot.clone(), comment: "drop".into() }, on).unwrap();
    // Lavender in the hot cue picker is Purple among the memory colours.
    automate(w, CueEdit::Colour { cue: hot.clone(), colour: Some(60) }, on).unwrap();
    let (_, moved) = automate(w, CueEdit::Move { cue: hot.clone(), position_ms: 6000 }, on).unwrap();
    assert_eq!(memory(w), [(2000, 4000, String::new(), None), (6000, 0, "drop".to_owned(), Some(7))]);

    let LibraryEdit::Cues(revision) = moved else { unreachable!("a move records its cue rows alone") };
    w.undo_cue_revision(&revision).unwrap();
    assert_eq!(memory(w), [(2000, 0, "drop".to_owned(), Some(7)), (2000, 4000, String::new(), None)]);

    // With the option off, the memory cue keeps its own.
    automate(w, CueEdit::Comment { cue: hot.clone(), comment: "break".into() }, Options::default()).unwrap();
    assert_eq!(memory(w)[0].2, "drop");
    automate(w, CueEdit::Delete { cue: hot }, on).unwrap();
    assert_eq!(memory(w).len(), 2);
}

#[test]
fn copying_hot_cues_to_memory_cues_gives_a_memory_cue_already_there_the_hot_cues_name_and_colour() {
    use super::tools::{batch, Tool};
    let mut f = Fixture::new();
    let w = &mut f.writer;
    let track = track_id(0);
    let intro = w.add_cue(&track, 1, 2000).unwrap();
    w.set_cue_comment(&intro, "intro").unwrap();
    w.set_cue_colour(&intro, Some(22)).unwrap();
    w.add_cue(&track, 0, 2000).unwrap();
    let drop = w.add_cue(&track, 2, 5000).unwrap();
    w.set_cue_colour(&drop, Some(38)).unwrap();
    let (_, count) = batch(w, std::slice::from_ref(&track), Tool::CopyHotToMemory, false).unwrap();
    assert_eq!(count, 2);
    let mut memory: Vec<_> = w.cue_rows(&track).unwrap().into_iter()
        .filter_map(|row| row.memory_entry().map(|(_, start, _)| (start, row.note().to_owned(), row.memory_colour())))
        .collect();
    memory.sort_by_key(|row| row.0);
    // Green and orange in the hot cue picker are Green (4) and Orange (2).
    assert_eq!(memory, [(2000, "intro".to_owned(), Some(4)), (5000, String::new(), Some(2))]);
    assert!(batch(w, std::slice::from_ref(&track), Tool::CopyHotToMemory, false).unwrap().0.is_empty());
}

#[test]
fn replacing_memory_cues_with_hot_cues_keeps_memory_loops_and_undoes_in_one_step() {
    use super::tools::{batch, Tool};
    let mut f = Fixture::new();
    let w = &mut f.writer;
    let [track, no_hot] = [track_id(0), track_id(1)];
    let intro = w.add_cue(&track, 1, 2000).unwrap();
    w.set_cue_comment(&intro, "intro").unwrap();
    w.set_cue_colour(&intro, Some(22)).unwrap();
    w.add_beat_loop(&track, 2, 8000, 10_000, Some((4, 1))).unwrap();
    let old = w.add_cue(&track, 0, 2000).unwrap();
    w.set_cue_comment(&old, "old").unwrap();
    w.add_cue(&track, 0, 5000).unwrap();
    w.add_beat_loop(&track, 0, 8000, 10_000, Some((4, 1))).unwrap();
    w.add_beat_loop(&track, 0, 12_000, 14_000, Some((4, 1))).unwrap();
    w.add_cue(&no_hot, 0, 3000).unwrap();
    let memory = |w: &Writer, track: &str| {
        let mut rows: Vec<_> = w.cue_rows(track).unwrap().into_iter()
            .filter_map(|row| row.memory_entry().map(|(_, start, end)| (start, end, row.note().to_owned())))
            .collect();
        rows.sort();
        rows
    };
    let before = [memory(w, &track), memory(w, &no_hot)];

    let tracks = [track.clone(), no_hot.clone()];
    let (edit, count) = batch(w, &tracks, Tool::ReplaceMemoryWithHot, false).unwrap();
    assert_eq!(count, 1);
    // The stale cue at 5000 is gone, the loops stay, and the hot loop's
    // memory loop is the one already there rather than a second.
    let replaced = [(2000, 0, "intro".to_owned()), (8000, 10_000, String::new()), (12_000, 14_000, String::new())];
    assert_eq!(memory(w, &track), replaced);
    assert_eq!(memory(w, &no_hot), before[1]);

    let location = w.library().location().clone();
    let db = Library::open(location.clone(), OpenMode::ReadOnly).unwrap();
    let state = AppState::with_backups(f.root.path().join("app-backups"));
    state.set_library(rbl_index::load(&db).unwrap().0, false, db.schema().db_version, 0, location);
    state.edit_history.lock().record(LibraryEdit::CueTools(edit), Tool::ReplaceMemoryWithHot.label());
    crate::commands::step_history(&state, true).unwrap();
    assert_eq!([memory(w, &track), memory(w, &no_hot)], before);
    crate::commands::step_history(&state, false).unwrap();
    assert_eq!(memory(w, &track), replaced);

    // A hot cue where a memory loop starts copies nothing, but the delete
    // still counts, so the command records it for Undo.
    w.add_beat_loop(&no_hot, 0, 6000, 8000, Some((4, 1))).unwrap();
    w.add_cue(&no_hot, 1, 6000).unwrap();
    let (edit, count) = batch(w, std::slice::from_ref(&no_hot), Tool::ReplaceMemoryWithHot, false).unwrap();
    assert_eq!(count, 1);
    assert!(!edit.is_empty());
    assert_eq!(memory(w, &no_hot), [(6000, 8000, String::new())]);
}
