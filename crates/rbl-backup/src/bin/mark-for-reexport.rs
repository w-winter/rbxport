use std::collections::BTreeSet;
use std::io::{self, Write};
use std::process::ExitCode;

use rbl_backup::{Error, Result};
use rbl_db::write::{Writer, ATTRIBUTE_PLAYLIST};
use rbl_db::Library;

const USAGE: &str = "Usage: mark-for-reexport (--playlist NAME | --all) [--apply]
Preview how many tracks to mark for USB re-export through rekordbox.
With --apply, back up the Collection database and mark the selected tracks.
Quit RBXport and rekordbox before applying. This command never writes to the USB.";

enum Selection<'a> {
    Playlist(&'a str),
    All,
}

impl Selection<'_> {
    fn tracks(&self, db: &Library) -> Result<BTreeSet<String>> {
        let conn = db.connection();
        let tracks = match self {
            Self::All => {
                let mut stmt =
                    conn.prepare("SELECT ID FROM djmdContent WHERE rb_local_deleted=0")?;
                let rows = stmt.query_map([], |row| row.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            }
            Self::Playlist(name) => {
                let id: String = conn.query_one(
                    "SELECT ID FROM djmdPlaylist WHERE Name=?1 AND Attribute=?2 AND rb_local_deleted=0",
                    rusqlite::params![name, ATTRIBUTE_PLAYLIST],
                    |row| row.get(0),
                ).map_err(|error| match error {
                    rusqlite::Error::QueryReturnedNoRows => Error::Refused(format!("No regular playlist named {name:?}.")),
                    rusqlite::Error::QueryReturnedMoreThanOneRow => Error::Refused(format!("Give {name:?} a unique playlist name first.")),
                    other => other.into(),
                })?;
                let mut stmt = conn.prepare(
                    "SELECT c.ID FROM djmdSongPlaylist s JOIN djmdContent c ON c.ID=s.ContentID
                     WHERE s.PlaylistID=?1 AND s.rb_local_deleted=0 AND c.rb_local_deleted=0",
                )?;
                let rows = stmt.query_map([id], |row| row.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            }
        };
        Ok(tracks)
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        writeln!(io::stdout(), "{USAGE}")?;
        return Ok(());
    }
    let apply = args.last().is_some_and(|arg| arg == "--apply");
    if apply {
        args.pop();
    }
    let selection = match args.as_slice() {
        [flag, name] if flag == "--playlist" => Selection::Playlist(name),
        [flag] if flag == "--all" => Selection::All,
        _ => return Err(Error::Refused(USAGE.into())),
    };
    let state = rbl_backup::state_dir();
    if rbl_backup::journal::pending(&state) || rbl_backup::analysis_edit_pending(&state) {
        return Err(Error::Refused(
            "Open RBXport to finish library recovery, then quit it and try again.".into(),
        ));
    }
    let location = rbl_db::detect()?;
    writeln!(io::stdout(), "Collection: {}", location.master_db.display())?;
    if !apply {
        let db = Library::open(location, rbl_db::OpenMode::ReadOnly)?;
        let count = selection.tracks(&db)?.len();
        let noun = if count == 1 { "track" } else { "tracks" };
        writeln!(io::stdout(), "Preview: {count} {noun}. No changes made.")?;
        return Ok(());
    }
    let mut writer = Writer::open(location, state.join("re-export"))?;
    let tracks = selection.tracks(writer.library())?;
    let backup = writer.mark_for_reexport(&tracks)?;
    writeln!(io::stdout(), "Backup: {}", backup.display())?;
    writeln!(
        io::stdout(),
        "Tracks marked: {}. In rekordbox, select them and choose Export Track to update the USB.",
        tracks.len()
    )?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
