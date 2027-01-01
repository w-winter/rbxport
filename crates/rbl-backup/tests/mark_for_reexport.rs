// Only debug builds can write to an explicitly named RBXPORT_TEST_FIXTURE.
#![cfg(debug_assertions)]

use std::process::Command;

use rbl_db::fixture::{self, track_id, Shape};
use rbl_db::{Library, LibraryLocation, OpenMode};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn fixture() -> Result<(tempfile::TempDir, LibraryLocation, Command), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let location = fixture::build(
        root.path(),
        Shape {
            tracks: 3,
            playlists: 2,
            tracks_per_playlist: 2,
            history_sessions: 0,
            ..Shape::default()
        },
    )?;
    let options = root.path().join("options.json");
    fixture::write_options_json(
        &options,
        &location.master_db.to_string_lossy(),
        fixture::FIXTURE_PASSPHRASE,
    )?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_mark-for-reexport"));
    command
        .env(rbl_db::TEST_ENV, "1")
        .env(rbl_db::OPTIONS_ENV, options)
        .env("RBXPORT_TEST_FIXTURE", root.path())
        .env(rbl_backup::STATE_DIR_ENV, root.path().join("state"));
    Ok((root, location, command))
}

fn revisions(location: &LibraryLocation) -> Result<Vec<(i64, i64)>, Box<dyn std::error::Error>> {
    let db = Library::open(location.clone(), OpenMode::ReadOnly)?;
    let mut stmt = db.connection().prepare(
        "SELECT COALESCE(TrackInfoUpdated,0)+0, COALESCE(CueUpdated,0)+0
         FROM djmdContent WHERE rb_local_deleted=0 ORDER BY ID",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[test]
fn preview_then_apply_marks_only_the_playlist_and_saves_the_original() -> TestResult {
    let (root, mut location, mut command) = fixture()?;
    let db = Library::open(location.clone(), OpenMode::ReadWrite)?;
    db.connection().execute(
        "UPDATE djmdContent SET TrackInfoUpdated='12', CueUpdated='9', Commnt='A: intro' WHERE ID=?1",
        [track_id(0)],
    )?;
    drop(db);
    fixture::add_raw_cue(&location, 0, 1200)?;
    let before = revisions(&location)?;
    let preview = command.args(["--playlist", "Playlist 0"]).output()?;
    assert!(preview.status.success());
    assert!(String::from_utf8(preview.stdout)?.contains("2 tracks"));
    assert_eq!(revisions(&location)?, before);
    assert!(!root.path().join("state").exists());

    let applied = command.arg("--apply").output()?;
    assert!(
        applied.status.success(),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    assert_eq!(revisions(&location)?, [(13, 10), (1, 1), (0, 0)]);
    let db = Library::open(location.clone(), OpenMode::ReadOnly)?;
    let saved: (String, i64) = db.connection().query_row(
        "SELECT c.Commnt, q.InMsec FROM djmdContent c JOIN djmdCue q ON c.ID=q.ContentID WHERE c.ID=?1",
        [track_id(0)], |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(saved, ("A: intro".into(), 1200));
    let output = String::from_utf8(applied.stdout)?;
    location.master_db = output
        .lines()
        .find_map(|s| s.strip_prefix("Backup: "))
        .ok_or("no backup path")?
        .into();
    assert_eq!(revisions(&location)?, before);
    Ok(())
}

#[test]
fn ambiguous_playlist_and_failed_backup_refuse_writes() -> TestResult {
    let (root, location, mut command) = fixture()?;
    let db = Library::open(location.clone(), OpenMode::ReadWrite)?;
    db.connection()
        .execute("UPDATE djmdPlaylist SET Name='Same'", [])?;
    let result = command.args(["--playlist", "Same", "--apply"]).output()?;
    assert!(!result.status.success());
    assert_eq!(revisions(&location)?, [(0, 0); 3]);
    assert!(!root.path().join("state").exists());
    db.connection().execute(
        "UPDATE djmdPlaylist SET Name='Other' WHERE ID=?1",
        [fixture::playlist_id(1)],
    )?;
    drop(db);
    std::fs::write(root.path().join("state"), b"blocked")?;
    let result = command.output()?;
    assert!(!result.status.success());
    assert_eq!(revisions(&location)?, [(0, 0); 3]);
    Ok(())
}

#[test]
fn a_failed_track_rolls_back_the_whole_collection() -> TestResult {
    let (_root, location, mut command) = fixture()?;
    let db = Library::open(location.clone(), OpenMode::ReadWrite)?;
    db.connection().execute_batch(
        "CREATE TRIGGER reject_second BEFORE UPDATE OF CueUpdated ON djmdContent
         WHEN OLD.Title='Track 001' BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;",
    )?;
    let result = command.args(["--all", "--apply"]).output()?;
    assert!(!result.status.success());
    assert!(String::from_utf8(result.stderr)?.contains("fixture failure"));
    assert_eq!(revisions(&location)?, [(0, 0); 3]);
    db.connection()
        .execute_batch("DROP TRIGGER reject_second")?;
    let applied = command.output()?;
    assert!(applied.status.success());
    assert_eq!(revisions(&location)?, [(1, 1); 3]);
    Ok(())
}
