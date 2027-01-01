use std::collections::BTreeSet;
use std::path::PathBuf;

use rbl_core::time;
use rusqlite::{params, TransactionBehavior};

use super::{next_usn, set_counter, Writer};
use crate::{DbError, Result};

impl Writer {
    /// Backs up the database, then advances the track and cue revisions for the
    /// next export from rekordbox. Returns the path to the database backup.
    /// A failed backup or a missing track leaves the entire selection unmarked.
    pub fn mark_for_reexport(&mut self, tracks: &BTreeSet<String>) -> Result<PathBuf> {
        if tracks.is_empty() {
            return Err(DbError::WriteRefused("No tracks to mark.".into()));
        }
        if self.library.location().is_real_install
            && crate::process_running(|name| matches!(name, "rbxport" | "rbxport.exe"))
        {
            return Err(DbError::WriteRefused(
                "Quit RBXport before marking tracks.".into(),
            ));
        }
        let backup = self.back_up_now()?;
        // Check for rekordbox again after the snapshot, immediately before writing.
        self.prepare()?;
        let stamp = time::now();
        let tx = self
            .library
            .connection_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut usn = next_usn(&tx)?;
        let mut mark = tx.prepare(
            "UPDATE djmdContent SET TrackInfoUpdated = COALESCE(TrackInfoUpdated, 0) + 1,
                    CueUpdated = COALESCE(CueUpdated, 0) + 1, rb_local_usn = ?2, updated_at = ?3
             WHERE ID = ?1 AND rb_local_deleted = 0",
        )?;
        for (index, id) in tracks.iter().enumerate() {
            if index > 0 {
                usn = usn
                    .checked_add(1)
                    .ok_or_else(|| DbError::WriteRefused("local update counter overflow".into()))?;
            }
            if mark.execute(params![id, usn, stamp])? != 1 {
                return Err(DbError::WriteRefused(format!(
                    "Track {id} is not in the library."
                )));
            }
        }
        drop(mark);
        set_counter(&tx, usn)?;
        tx.commit()?;
        Ok(backup)
    }
}
