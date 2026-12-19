//! The orders Sort Items can put a folder's children in.
//!
//! A row's own `updated_at` says nothing about when a playlist last
//! changed: moving or sorting a playlist rewrites it on every sibling, and so
//! does rekordbox's own new playlist, which goes in at the top [OBS: the
//! user's library and rekordbox's backups of it, 2026-12-19: making one
//! playlist stamped all 232 of its siblings]. What a playlist holds is dated
//! by its `djmdSongPlaylist` rows instead, which a move leaves alone: a
//! track's row is made when it is filed, and stamped again when it is taken
//! out (the row stays, deleted) or its place in the list changes.
//!
//! rekordbox writes every stamp as UTC text of one width,
//! `YYYY-MM-DD HH:MM:SS.mmm +00:00`, as `rbl_core::time` does, so text order
//! is time order.

use std::cmp::Ordering;

use rusqlite::{params, Connection};
use serde::Deserialize;

/// What Sort Items compares a folder's children by. Folders and playlists
/// are sorted together, one level down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortBy {
    /// Their names, in the caller's collation: rekordbox's own Sort Items.
    Name,
    /// When each last changed. A playlist changes when a track is filed in
    /// it, taken out or moved within it, and is as old as its creation until
    /// then; an intelligent playlist's rule edits and any rename go
    /// unrecorded, so it is dated by its creation. A folder is as recent as
    /// the newest thing under it, at any depth.
    Modified,
    /// When each was created.
    Created,
}

/// Which way Sort Items runs. Equal dates fall back to names A to Z either
/// way, and equal names keep the order they had.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortDirection {
    /// Names A to Z, dates oldest first. rekordbox's own Sort Items.
    Ascending,
    /// Names Z to A, dates newest first.
    Descending,
}

/// A child as the sort compares it.
struct Child {
    id: String,
    name: String,
    created: String,
    modified: String,
}

/// `parent`'s live children, their ids in the order they stand and in the
/// order `by` and `direction` give them. The sort is stable, and dates that
/// tie fall back to `compare_names`.
pub(super) fn child_orders(
    conn: &Connection,
    parent: &str,
    by: SortBy,
    direction: SortDirection,
    mut compare_names: impl FnMut(&str, &str) -> Ordering,
) -> rusqlite::Result<(Vec<String>, Vec<String>)> {
    // `UNION`, not `UNION ALL`, so a loop in `ParentID` ends the walk.
    let mut stmt = conn.prepare(
        "WITH RECURSIVE under(top, id) AS (
             SELECT ID, ID FROM djmdPlaylist WHERE ParentID = ?1 AND rb_local_deleted = 0
             UNION
             SELECT under.top, p.ID FROM djmdPlaylist p JOIN under ON p.ParentID = under.id
             WHERE p.rb_local_deleted = 0
         ),
         filed(id, at) AS (
             SELECT PlaylistID, MAX(updated_at) FROM djmdSongPlaylist
             WHERE PlaylistID IN (SELECT id FROM under) GROUP BY PlaylistID
         )
         SELECT c.ID, COALESCE(c.Name, ''), c.created_at,
                MAX(MAX(n.created_at, COALESCE(filed.at, '')))
         FROM djmdPlaylist c
         JOIN under ON under.top = c.ID
         JOIN djmdPlaylist n ON n.ID = under.id
         LEFT JOIN filed ON filed.id = under.id
         GROUP BY c.ID
         ORDER BY c.Seq, c.ID",
    )?;
    let children: Vec<Child> = stmt
        .query_map(params![parent], |r| {
            Ok(Child { id: r.get(0)?, name: r.get(1)?, created: r.get(2)?, modified: r.get(3)? })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let before = children.iter().map(|child| child.id.clone()).collect();
    let mut sorted = children;
    let towards = |ordering: Ordering| match direction {
        SortDirection::Ascending => ordering,
        SortDirection::Descending => ordering.reverse(),
    };
    match by {
        SortBy::Name => sorted.sort_by(|a, b| towards(compare_names(&a.name, &b.name))),
        SortBy::Modified => {
            sorted.sort_by(|a, b| towards(a.modified.cmp(&b.modified)).then_with(|| compare_names(&a.name, &b.name)));
        }
        SortBy::Created => {
            sorted.sort_by(|a, b| towards(a.created.cmp(&b.created)).then_with(|| compare_names(&a.name, &b.name)));
        }
    }
    Ok((before, sorted.into_iter().map(|child| child.id).collect()))
}
