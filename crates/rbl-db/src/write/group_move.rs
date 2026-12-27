//! Several playlists and folders moved together: the tree's drag of a
//! multiple selection, as one Undo step.
//!
//! The edit keeps the whole child order of every folder the move touched,
//! before and after, rather than one move per node: each node's own place
//! depends on where the others were, so single moves replayed in turn land a
//! group in the wrong order whenever some of it starts ahead of the drop.

use std::collections::HashSet;

use rbl_core::time;
use rusqlite::{params, Connection, TransactionBehavior};

use super::{is_descendant, next_usn, node_exists, refuse_unless_folder, set_counter, Changed, Writer, ROOT};
use crate::{DbError, Result};

/// One group move: each folder it touched (the destination and every folder
/// a node came from) with its live children in order, as they were and as
/// the move left them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistGroupMove {
    before: Vec<(String, Vec<String>)>,
    after: Vec<(String, Vec<String>)>,
}

impl PlaylistGroupMove {
    /// The group was dropped where it already was, and nothing was written.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.before == self.after
    }
}

impl Writer {
    /// Moves `ids`, in the order given, under `parent` (a folder or [`ROOT`])
    /// as one consecutive run starting at `index`, counted among `parent`'s
    /// children once every one of `ids` has been lifted out; `None` appends.
    ///
    /// Refused, with nothing written, when `ids` is empty or repeats one,
    /// names a node that is not there or one inside another of them (it would
    /// be pulled out of the folder moving with it), or would put a folder
    /// inside itself. All of it is one transaction.
    pub fn move_group_with_undo(
        &mut self,
        ids: &[String],
        parent: &str,
        index: Option<usize>,
    ) -> Result<(Changed, PlaylistGroupMove)> {
        self.prepare()?;
        let stamp = time::now();
        let tx = self.library.connection_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let moving: HashSet<&str> = ids.iter().map(String::as_str).collect();
        if ids.is_empty() || moving.len() != ids.len() {
            return Err(DbError::WriteRefused("a move needs each playlist once".to_owned()));
        }
        refuse_unless_folder(&tx, parent)?;
        let mut parents = vec![parent.to_owned()];
        for id in ids {
            if !node_exists(&tx, id)? {
                return Err(DbError::WriteRefused(format!("no playlist or folder {id}")));
            }
            if parent == id || is_descendant(&tx, parent, id)? {
                return Err(DbError::WriteRefused("that would put a folder inside itself".to_owned()));
            }
            let from = parent_of(&tx, id)?;
            if ancestor_in(&tx, &from, &moving)? {
                return Err(DbError::WriteRefused(
                    "a playlist moves with the folder it is in".to_owned(),
                ));
            }
            if !parents.contains(&from) {
                parents.push(from);
            }
        }

        let before = parents.iter()
            .map(|p| Ok((p.clone(), live_children(&tx, p)?)))
            .collect::<Result<Vec<_>>>()?;
        let after = before.iter().map(|(p, children)| {
            let mut order: Vec<String> = children.iter().filter(|id| !moving.contains(id.as_str())).cloned().collect();
            if p == parent {
                let at = index.unwrap_or(order.len()).min(order.len());
                order.splice(at..at, ids.iter().cloned());
            }
            (p.clone(), order)
        }).collect();
        let edit = PlaylistGroupMove { before, after };
        if edit.is_empty() {
            return Ok((Changed { rows: 0, usn: 0 }, edit));
        }
        let changed = place_children(&tx, &edit.after, &stamp)?;
        tx.commit()?;
        Ok((changed, edit))
    }

    /// Puts every folder the move touched back as it was, refused as a
    /// [`DbError::Conflict`] unless each is still as the move left it.
    pub fn undo_group_move(&mut self, edit: &PlaylistGroupMove) -> Result<Changed> {
        self.replace_families(&edit.after, &edit.before)
    }

    /// Moves the group again, refused unless every folder is as the undo left it.
    pub fn redo_group_move(&mut self, edit: &PlaylistGroupMove) -> Result<Changed> {
        self.replace_families(&edit.before, &edit.after)
    }

    fn replace_families(&mut self, expected: &[(String, Vec<String>)], wanted: &[(String, Vec<String>)]) -> Result<Changed> {
        self.prepare()?;
        let stamp = time::now();
        let tx = self.library.connection_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (parent, children) in expected {
            if &live_children(&tx, parent)? != children {
                return Err(DbError::Conflict("the playlists there have changed since".to_owned()));
            }
        }
        let changed = place_children(&tx, wanted, &stamp)?;
        tx.commit()?;
        Ok(changed)
    }
}

fn parent_of(conn: &Connection, id: &str) -> Result<String> {
    Ok(conn.query_row(
        "SELECT ParentID FROM djmdPlaylist WHERE ID = ?1 AND rb_local_deleted = 0",
        params![id],
        |r| r.get(0),
    )?)
}

/// Whether `folder`, or a folder above it, is one of `ids`.
fn ancestor_in(conn: &Connection, folder: &str, ids: &HashSet<&str>) -> Result<bool> {
    let mut at = folder.to_owned();
    // Bounded as `is_descendant` is, so a corrupt parent chain that loops ends.
    for _ in 0..256 {
        if at == ROOT {
            return Ok(false);
        }
        if ids.contains(at.as_str()) {
            return Ok(true);
        }
        at = parent_of(conn, &at)?;
    }
    Err(DbError::WriteRefused("cyclic or excessively deep playlist tree".into()))
}

fn live_children(conn: &Connection, parent: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT ID FROM djmdPlaylist WHERE ParentID = ?1 AND rb_local_deleted = 0 ORDER BY Seq, ID",
    )?;
    let ids = stmt.query_map(params![parent], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// Gives each folder its children in order, `ParentID` and `Seq` both, each
/// row with a fresh USN.
fn place_children(conn: &Connection, families: &[(String, Vec<String>)], stamp: &str) -> Result<Changed> {
    let mut rows = 0;
    let mut usn = 0;
    for (parent, order) in families {
        for (seq, node) in order.iter().enumerate() {
            usn = next_usn(conn)?;
            let seq = i64::try_from(seq).unwrap_or(i64::MAX);
            rows += conn.execute(
                "UPDATE djmdPlaylist SET ParentID = ?1, Seq = ?2, rb_local_usn = ?3, updated_at = ?4
                 WHERE ID = ?5 AND rb_local_deleted = 0",
                params![parent, seq, usn, stamp, node],
            )?;
        }
    }
    set_counter(conn, usn)?;
    Ok(Changed { rows, usn })
}
