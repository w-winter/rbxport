use super::{apply_recorded, write_error, AppResult, CueChange, CueEdit, CueKind, LibraryEdit};
use rbl_db::write::{CueRevision, CueRow, TrackEdit, Writer};
use rbl_db::DbError;
use serde::Deserialize;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub auto_memory: bool,
    pub sync_comments: bool,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Tool {
    CopyHotToMemory,
    CopyMemoryToHot,
    ReplaceMemoryWithHot,
    ReplaceCueComments,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Self::CopyHotToMemory => "Copy Hot Cues to Memory Cues",
            Self::CopyMemoryToHot => "Copy Memory Cues to Hot Cues",
            Self::ReplaceMemoryWithHot => "Replace Memory Cues with Hot Cues",
            Self::ReplaceCueComments => "Replace Track Comments with Hot Cue Comments",
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Batch {
    cues: Vec<CueRevision>,
    comments: Vec<TrackEdit>,
}

impl Batch {
    /// Cue changes alone, one per track, for an edit that leaves comments as they are.
    pub fn of_cues(cues: Vec<CueRevision>) -> Self {
        Self { cues, comments: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.cues.is_empty() && self.comments.is_empty()
    }

    pub fn check(&self, writer: &Writer, undo: bool) -> Result<(), DbError> {
        for revision in &self.cues {
            if let Some(reason) = writer.cue_revision_conflict(revision, undo)? {
                return Err(DbError::Conflict(reason));
            }
        }
        self.comments
            .iter()
            .try_for_each(|edit| writer.check_track_edit(edit, undo))
    }

    pub fn step(&self, writer: &mut Writer, undo: bool) -> Result<(), DbError> {
        let mut done = Vec::new();
        let result = (|| {
            for revision in &self.cues {
                step_cue(writer, revision, undo)?;
                done.push(revision);
            }
            if !self.comments.is_empty() {
                writer.step_track_edits_at_once(&self.comments, undo)?;
            }
            Ok(())
        })();
        if result.is_err() {
            for revision in done.into_iter().rev() {
                step_cue(writer, revision, !undo)?;
            }
        }
        result
    }

    fn replace_comment(
        &mut self,
        writer: &mut Writer,
        track: &str,
        rows: &[CueRow],
    ) -> Result<(), DbError> {
        let mut notes: Vec<_> = rows
            .iter()
            .filter_map(|row| {
                let letter = row.hot_letter()?;
                let note = row.note().trim();
                (!note.is_empty() && !note.starts_with("Cue ")).then_some((letter, note))
            })
            .collect();
        // A track with no named hot cue keeps whatever comment it has.
        if notes.is_empty() {
            return Ok(());
        }
        notes.sort_by_key(|&(letter, _)| letter);
        let text = notes
            .into_iter()
            .map(|(letter, note)| format!("{letter}: {note}"))
            .collect::<Vec<_>>()
            .join(", ");
        let (_, edit) = writer.set_comment_with_undo(track, &text)?;
        if !edit.is_empty() {
            self.comments.push(edit);
        }
        Ok(())
    }
}

fn step_cue(writer: &mut Writer, revision: &CueRevision, undo: bool) -> Result<(), DbError> {
    if undo {
        writer.undo_cue_revision(revision)?;
    } else {
        writer.redo_cue_revision(revision)?;
    }
    Ok(())
}

/// Deletes the memory cues in `rows`, keeping memory loops.
fn clear_memory_cues(writer: &mut Writer, rows: &[CueRow]) -> Result<(), DbError> {
    rows.iter()
        .filter(|row| row.memory_entry().is_some_and(|(_, start, end)| end <= start))
        .try_for_each(|row| writer.delete_cue(row.id()).map(drop))
}

fn copy(writer: &mut Writer, track: &str, source: &CueRow, kind: u8) -> Result<(), DbError> {
    let (start, end) = source.points();
    let id = if end > start {
        writer.add_beat_loop(track, kind, start, end, source.beat_loop())?
    } else {
        writer.add_cue(track, kind, start)?
    };
    if !source.note().is_empty() {
        writer.set_cue_comment(&id, source.note())?;
    }
    if kind == rbl_index::Cue::MEMORY && source.hot_kind().is_some() {
        if let Some(colour) = source.hot_colour().and_then(rbl_anlz::memory_colour_for_hot) {
            writer.set_cue_colour(&id, Some(colour))?;
        }
    }
    Ok(())
}

/// The memory cues that go with hot cue `hot`: at its start, a loop only
/// with a loop. Nothing links the two rows, so they pair by where they are.
fn partners<'a>(rows: impl IntoIterator<Item = &'a CueRow>, hot: &CueRow) -> impl Iterator<Item = &'a CueRow> {
    let (start, end) = hot.points();
    rows.into_iter().filter(move |row| {
        row.memory_entry().is_some_and(|(_, from, to)| {
            from.abs_diff(start) <= super::CUE_TOLERANCE_MS && (to > from) == (end > start)
        })
    })
}

/// What a memory cue takes from its hot cue. Its colour is the memory
/// colour nearest the hot cue's ([`rbl_anlz::memory_colour_for_hot`]).
#[derive(Clone, Copy)]
enum Follow {
    Name,
    Colour,
    Position,
}

impl Follow {
    /// Gives `memory` this of `hot`'s; whether that changed it.
    fn apply(self, writer: &mut Writer, memory: &CueRow, hot: &CueRow) -> Result<bool, DbError> {
        match self {
            Self::Name if memory.note() != hot.note() => {
                writer.set_cue_comment(memory.id(), hot.note())?;
            }
            Self::Colour => {
                let colour = hot.hot_colour().and_then(rbl_anlz::memory_colour_for_hot);
                if memory.memory_colour() == colour {
                    return Ok(false);
                }
                writer.set_cue_colour(memory.id(), colour)?;
            }
            Self::Position if memory.points().0 != hot.points().0 => {
                writer.move_cue(memory.id(), hot.points().0)?;
            }
            Self::Name | Self::Position => return Ok(false),
        }
        Ok(true)
    }
}

fn copy_rows(
    writer: &mut Writer,
    track: &str,
    rows: &[CueRow],
    to_memory: bool,
) -> Result<usize, DbError> {
    let (targets, mut sources): (Vec<_>, Vec<_>) = rows
        .iter()
        .filter(|row| row.memory_entry().is_some() || row.hot_kind().is_some())
        .partition(|row| row.memory_entry().is_some() == to_memory);
    let mut positions: Vec<_> = targets.iter().map(|row| row.points().0).collect();
    let mut free =
        ('A'..='P').filter(|letter| !targets.iter().any(|row| row.hot_letter() == Some(*letter)));
    sources.sort_by_key(|row| row.points().0);
    let mut made = 0;
    for row in sources {
        let start = row.points().0;
        // A memory cue already at a hot cue's place takes its name and
        // colour; the position check below then passes over it.
        if to_memory {
            for memory in partners(targets.iter().copied(), row) {
                let named = Follow::Name.apply(writer, memory, row)?;
                let coloured = Follow::Colour.apply(writer, memory, row)?;
                made += usize::from(named || coloured);
            }
        }
        if positions
            .iter()
            .any(|&old| old.abs_diff(start) <= super::CUE_TOLERANCE_MS)
        {
            continue;
        }
        let kind = if to_memory {
            if positions.len() >= super::MEMORY_LIMIT {
                break;
            }
            rbl_index::Cue::MEMORY
        } else {
            let Some(kind) = free.next().and_then(rbl_index::Cue::kind_of_letter) else {
                break;
            };
            kind
        };
        copy(writer, track, row, kind)?;
        positions.push(start);
        made += 1;
    }
    Ok(made)
}

pub(super) fn batch(
    writer: &mut Writer,
    tracks: &[String],
    tool: Tool,
    sync_comments: bool,
) -> Result<(Batch, usize), DbError> {
    let mut changes = Batch::default();
    let mut count = 0;
    let result = tracks.iter().try_for_each(|track| {
        if !writer.has_track(track)? {
            return Err(DbError::WriteRefused(format!(
                "Track {track} is not in the library."
            )));
        }
        let before = writer.cue_rows(track)?;
        if tool == Tool::ReplaceCueComments {
            return changes.replace_comment(writer, track, &before);
        }
        let replace = tool == Tool::ReplaceMemoryWithHot;
        // A track without hot cues keeps its memory cues.
        if replace && !before.iter().any(|row| row.hot_kind().is_some()) {
            return Ok(());
        }
        let copied = if replace {
            clear_memory_cues(writer, &before)
                .and_then(|()| writer.cue_rows(track))
                .and_then(|rows| copy_rows(writer, track, &rows, true))
        } else {
            copy_rows(writer, track, &before, tool == Tool::CopyHotToMemory)
        };
        // Replacing has deleted cues even when it copies none back.
        if matches!(copied, Ok(0)) && !replace {
            return Ok(());
        }
        let after = writer.cue_rows(track)?;
        let revision = CueRevision::between(track, &before, &after);
        let revised = !revision.is_empty();
        if revised {
            changes.cues.push(revision);
        }
        let copied = copied?;
        // Replacing counts tracks, as it can change a track without copying a cue.
        count += if replace { usize::from(revised) } else { copied };
        if tool == Tool::CopyMemoryToHot && sync_comments {
            changes.replace_comment(writer, track, &after)?;
        }
        Ok(())
    });
    if let Err(error) = result {
        changes.step(writer, true)?;
        return Err(error);
    }
    if tool == Tool::ReplaceCueComments {
        count = changes.comments.len();
    }
    Ok((changes, count))
}

pub(super) fn automate(
    writer: &mut Writer,
    edit: CueEdit,
    options: Options,
) -> AppResult<(CueChange, LibraryEdit)> {
    let pair = options.auto_memory
        && matches!(
            edit,
            CueEdit::Add {
                kind: CueKind::Hot(_),
                ..
            } | CueEdit::AddLoop {
                kind: CueKind::Hot(_),
                ..
            }
        );
    // With the memory cue option on, the memory cue at a hot cue's place
    // follows its name, colour and moves. Found by where the hot cue was, as a
    // move takes it away.
    let follow = match &edit {
        CueEdit::Comment { cue, .. } => Some((Follow::Name, cue)),
        CueEdit::Colour { cue, .. } => Some((Follow::Colour, cue)),
        CueEdit::Move { cue, .. } => Some((Follow::Position, cue)),
        _ => None,
    }
    .filter(|_| options.auto_memory);
    let leader = match follow {
        Some((follow, cue)) => {
            let rows = writer.cue_rows(&super::owner_of(writer, cue)?).map_err(write_error)?;
            rows.into_iter().find(|row| row.id() == cue && row.hot_kind().is_some()).map(|row| (follow, row))
        }
        None => None,
    };
    let sync = options.sync_comments
        && matches!(
            edit,
            CueEdit::Comment { .. }
                | CueEdit::Slot { .. }
                | CueEdit::Delete { .. }
                | CueEdit::ClearDuplicateHot { .. }
        );
    let (change, mut revision) = apply_recorded(writer, edit)?;
    let mut changes = Batch::default();
    let result = (|| -> Result<(), DbError> {
        if pair {
            let rows = writer.cue_rows(&change.track)?;
            let source = rows
                .iter()
                .find(|row| row.id() == change.cue)
                .ok_or_else(|| DbError::Conflict("The new hot cue is missing.".into()))?;
            let memory: Vec<_> = rows.iter().filter_map(CueRow::memory_entry).collect();
            if memory.len() < super::MEMORY_LIMIT
                && !memory.iter().any(|(_, start, _)| {
                    start.abs_diff(source.points().0) <= super::CUE_TOLERANCE_MS
                })
            {
                copy(writer, &change.track, source, rbl_index::Cue::MEMORY)?;
                revision.extend(CueRevision::between(
                    &change.track,
                    &rows,
                    &writer.cue_rows(&change.track)?,
                ));
            }
        }
        if let Some((follow, before)) = &leader {
            let rows = writer.cue_rows(&change.track)?;
            if let Some(hot) = rows.iter().find(|row| row.id() == change.cue) {
                let mut followed = false;
                for memory in partners(&rows, before) {
                    followed |= follow.apply(writer, memory, hot)?;
                }
                if followed {
                    revision.extend(CueRevision::between(&change.track, &rows, &writer.cue_rows(&change.track)?));
                }
            }
        }
        if sync && revision.touches_hot_cue() {
            changes.replace_comment(writer, &change.track, &writer.cue_rows(&change.track)?)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        writer.undo_cue_revision(&revision).map_err(write_error)?;
        return Err(write_error(error));
    }
    if changes.comments.is_empty() {
        return Ok((change, LibraryEdit::Cues(revision)));
    }
    changes.cues.push(revision);
    Ok((change, LibraryEdit::CueTools(changes)))
}
