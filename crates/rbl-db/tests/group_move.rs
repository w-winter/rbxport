//! Several playlists and folders moved together, as one Undo step.
//!
//! Every test builds its own encrypted library in a tempdir; nothing here can
//! reach an installed library.
#![allow(clippy::pedantic, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rbl_db::fixture::{self, Shape};
use rbl_db::write::{Writer, ROOT};
use rbl_db::DbError;
use rusqlite::params;

struct Fixture {
    _dir: tempfile::TempDir,
    writer: Writer,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let location = fixture::build(dir.path(), Shape::default()).expect("build the fixture");
    let writer = Writer::open(location, dir.path().join("backups")).expect("open for writing");
    Fixture { _dir: dir, writer }
}

impl Fixture {
    /// A parent's children by name, in the order the tree reads them.
    fn names(&self, parent: &str) -> Vec<String> {
        let mut stmt = self
            .writer
            .library()
            .connection()
            .prepare("SELECT Name FROM djmdPlaylist WHERE ParentID = ?1 AND rb_local_deleted = 0 ORDER BY Seq, ID")
            .unwrap();
        stmt.query_map(params![parent], |r| r.get(0)).unwrap().filter_map(Result::ok).collect()
    }

    fn seqs(&self, parent: &str) -> Vec<i64> {
        let mut stmt = self
            .writer
            .library()
            .connection()
            .prepare("SELECT Seq FROM djmdPlaylist WHERE ParentID = ?1 AND rb_local_deleted = 0 ORDER BY Seq, ID")
            .unwrap();
        stmt.query_map(params![parent], |r| r.get(0)).unwrap().filter_map(Result::ok).collect()
    }

    /// A folder "Home" holding playlists a, b, c, d and e, in that order.
    fn home(&mut self) -> (String, Vec<String>) {
        let home = self.writer.create_folder("Home", ROOT).unwrap();
        let ids = ["a", "b", "c", "d", "e"].map(|name| self.writer.create_playlist(name, &home).unwrap());
        // New playlists go first, as rekordbox puts them: put them in name order.
        for (at, id) in ids.iter().enumerate() {
            self.writer.move_to(id, &home, Some(at)).unwrap();
        }
        assert_eq!(self.names(&home), ["a", "b", "c", "d", "e"]);
        (home, ids.to_vec())
    }
}

#[test]
fn a_group_from_one_folder_lands_together_where_it_was_dropped() {
    let mut f = fixture();
    let (home, ids) = f.home();
    // a and b, both ahead of the place, to after d: index 2 among c, d, e.
    let (_, edit) = f.writer.move_group_with_undo(&[ids[0].clone(), ids[1].clone()], &home, Some(2)).unwrap();
    assert!(!edit.is_empty());
    assert_eq!(f.names(&home), ["c", "d", "a", "b", "e"]);
    assert_eq!(f.seqs(&home), [0, 1, 2, 3, 4]);
}

#[test]
fn the_group_keeps_the_order_it_was_given_and_closes_up_where_it_came_from() {
    let mut f = fixture();
    let (home, ids) = f.home();
    let away = f.writer.create_folder("Away", ROOT).unwrap();
    f.writer.create_playlist("x", &away).unwrap();
    f.writer.move_group_with_undo(&[ids[3].clone(), ids[1].clone()], &away, None).unwrap();
    assert_eq!(f.names(&away), ["x", "d", "b"]);
    assert_eq!(f.names(&home), ["a", "c", "e"]);
    assert_eq!(f.seqs(&home), [0, 1, 2]);
}

#[test]
fn playlists_from_different_folders_move_as_one_group() {
    let mut f = fixture();
    let (home, ids) = f.home();
    let away = f.writer.create_folder("Away", ROOT).unwrap();
    let x = f.writer.create_playlist("x", &away).unwrap();
    f.writer.create_playlist("y", &away).unwrap();
    f.writer.move_to(&x, &away, Some(0)).unwrap();
    assert_eq!(f.names(&away), ["x", "y"]);
    // x from Away and e from Home, to the top of Home.
    f.writer.move_group_with_undo(&[x.clone(), ids[4].clone()], &home, Some(0)).unwrap();
    assert_eq!(f.names(&home), ["x", "e", "a", "b", "c", "d"]);
    assert_eq!(f.names(&away), ["y"]);
}

#[test]
fn undo_puts_every_folder_back_and_redo_moves_them_again() {
    let mut f = fixture();
    let (home, ids) = f.home();
    let away = f.writer.create_folder("Away", ROOT).unwrap();
    f.writer.create_playlist("x", &away).unwrap();
    let (_, edit) = f.writer.move_group_with_undo(&[ids[0].clone(), ids[2].clone()], &away, Some(0)).unwrap();
    assert_eq!(f.names(&away), ["a", "c", "x"]);

    f.writer.undo_group_move(&edit).unwrap();
    assert_eq!(f.names(&home), ["a", "b", "c", "d", "e"]);
    assert_eq!(f.names(&away), ["x"]);
    assert_eq!(f.seqs(&home), [0, 1, 2, 3, 4]);

    f.writer.redo_group_move(&edit).unwrap();
    assert_eq!(f.names(&away), ["a", "c", "x"]);
    assert_eq!(f.names(&home), ["b", "d", "e"]);
}

#[test]
fn undo_is_refused_once_a_folder_it_touched_has_changed() {
    let mut f = fixture();
    let (home, ids) = f.home();
    let (_, edit) = f.writer.move_group_with_undo(&[ids[0].clone(), ids[1].clone()], &home, None).unwrap();
    f.writer.create_playlist("since", &home).unwrap();
    let before = f.names(&home);
    assert!(matches!(f.writer.undo_group_move(&edit), Err(DbError::Conflict(_))));
    assert_eq!(f.names(&home), before, "a refused undo writes nothing");
}

#[test]
fn a_folder_cannot_be_moved_into_itself_or_below_itself() {
    let mut f = fixture();
    let (home, ids) = f.home();
    let inner = f.writer.create_folder("Inner", &home).unwrap();
    let before = f.names(&home);
    assert!(matches!(f.writer.move_group_with_undo(&[ids[0].clone(), home.clone()], &home, None), Err(DbError::WriteRefused(_))));
    assert!(matches!(f.writer.move_group_with_undo(std::slice::from_ref(&home), &inner, None), Err(DbError::WriteRefused(_))));
    assert_eq!(f.names(&home), before, "a refused move writes nothing");
}

#[test]
fn a_playlist_listed_with_the_folder_it_is_in_is_refused() {
    let mut f = fixture();
    let (home, ids) = f.home();
    let away = f.writer.create_folder("Away", ROOT).unwrap();
    // It would be pulled out of the folder moving with it.
    assert!(matches!(f.writer.move_group_with_undo(&[home.clone(), ids[0].clone()], &away, None), Err(DbError::WriteRefused(_))));
    assert_eq!(f.names(&home), ["a", "b", "c", "d", "e"]);
}

#[test]
fn nothing_duplicated_empty_or_into_a_playlist() {
    let mut f = fixture();
    let (home, ids) = f.home();
    assert!(matches!(f.writer.move_group_with_undo(&[], &home, None), Err(DbError::WriteRefused(_))));
    assert!(matches!(f.writer.move_group_with_undo(&[ids[0].clone(), ids[0].clone()], &home, None), Err(DbError::WriteRefused(_))));
    assert!(matches!(f.writer.move_group_with_undo(&[ids[0].clone()], &ids[1], None), Err(DbError::WriteRefused(_))));
    assert_eq!(f.names(&home), ["a", "b", "c", "d", "e"]);
}

#[test]
fn a_group_dropped_where_it_already_is_writes_nothing() {
    let mut f = fixture();
    let (home, ids) = f.home();
    let (changed, edit) = f.writer.move_group_with_undo(&[ids[1].clone(), ids[2].clone()], &home, Some(1)).unwrap();
    assert!(edit.is_empty());
    assert_eq!(changed.rows, 0);
    assert_eq!(f.names(&home), ["a", "b", "c", "d", "e"]);
}
