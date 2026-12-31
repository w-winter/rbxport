use rbl_db::fixture::{self, track_id, Shape};
use rbl_db::write::{CueRevision, TrackField, Writer};
use rbl_db::{Library, OpenMode};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn revisions(db: &Library, track: &str) -> rusqlite::Result<(String, String, String)> {
    db.connection().query_row(
        "SELECT COALESCE(TrackInfoUpdated, ''), COALESCE(CueUpdated, ''), COALESCE(AnalysisUpdated, '')
         FROM djmdContent WHERE ID = ?1",
        [track],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
}

#[test]
fn rekordbox_can_distinguish_edited_track_info_from_an_earlier_export() -> TestResult {
    let dir = tempfile::tempdir()?;
    let location = fixture::build(dir.path(), Shape::default())?;
    let track = track_id(0);
    let mut writer = Writer::open(location.clone(), dir.path().join("backups"))?;
    writer.library().connection().execute(
        "UPDATE djmdContent SET TrackInfoUpdated='9', CueUpdated='15', AnalysisUpdated='11' WHERE ID=?1",
        [&track],
    )?;
    let (_, edit) = writer.set_comment_with_undo(&track, "A: intro, B: drop")?;
    let check = |writer: &Writer, info: &str| -> TestResult {
        assert_eq!(revisions(writer.library(), &track)?, (info.into(), "15".into(), "11".into()));
        Ok(())
    };
    check(&writer, "10")?;
    writer.set_comment(&track, "A: intro, B: drop")?;
    check(&writer, "10")?;
    writer.step_track_edits_at_once(std::slice::from_ref(&edit), true)?;
    check(&writer, "11")?;
    writer.redo_track_edit(&edit)?;
    check(&writer, "12")?;
    writer.set_field(&track, TrackField::Title, "Updated title")?;
    drop(writer);

    let db = Library::open(location, OpenMode::ReadWrite)?;
    assert_eq!(revisions(&db, &track)?, ("13".into(), "15".into(), "11".into()));
    assert_eq!(revisions(&db, &track_id(1))?, Default::default());
    // A different application manages its own revision when it saves a comment.
    db.connection().execute("UPDATE djmdContent SET Commnt='outro', TrackInfoUpdated='14' WHERE ID=?1", [&track])?;
    assert_eq!(revisions(&db, &track)?.0, "14");
    Ok(())
}

#[test]
fn cue_edits_and_history_make_an_existing_usb_cue_list_stale() -> TestResult {
    let dir = tempfile::tempdir()?;
    let location = fixture::build(dir.path(), Shape::default())?;
    let track = track_id(0);
    let mut writer = Writer::open(location, dir.path().join("backups"))?;
    let check = |writer: &Writer, cue: &str| -> TestResult {
        assert_eq!(revisions(writer.library(), &track)?, (String::new(), cue.into(), String::new()));
        Ok(())
    };
    let hot = writer.add_cue(&track, 1, 2000)?;
    check(&writer, "1")?;
    writer.set_cue_comment(&hot, "intro")?;
    check(&writer, "2")?;
    writer.set_cue_comment(&hot, "intro")?;
    check(&writer, "2")?;
    let memory = writer.add_cue(&track, 0, 2000)?;
    check(&writer, "3")?;
    let before = writer.cue_rows(&track)?;
    writer.delete_cue(&memory)?;
    check(&writer, "4")?;
    let revision = CueRevision::between(&track, &before, &writer.cue_rows(&track)?);
    writer.undo_cue_revision(&revision)?;
    check(&writer, "5")?;
    writer.redo_cue_revision(&revision)?;
    check(&writer, "6")?;
    Ok(())
}

#[test]
fn a_failed_export_revision_cannot_commit_the_edit() -> TestResult {
    let dir = tempfile::tempdir()?;
    let location = fixture::build(dir.path(), Shape::default())?;
    let mut writer = Writer::open(location, dir.path().join("backups"))?;
    let track = track_id(0);
    writer.library().connection().execute_batch(
        "CREATE TRIGGER refuse_revision BEFORE UPDATE OF CueUpdated, TrackInfoUpdated ON djmdContent
         BEGIN SELECT RAISE(ABORT, 'revision write failed'); END;",
    )?;
    assert!(writer.add_cue(&track, 1, 500).is_err());
    assert_eq!(writer.cue_rows(&track)?, []);
    assert!(writer.set_comment(&track, "intro").is_err());
    let comment: Option<String> = writer.library().connection().query_row(
        "SELECT Commnt FROM djmdContent WHERE ID=?1", [&track], |row| row.get(0),
    )?;
    assert!(comment.is_none());
    Ok(())
}
