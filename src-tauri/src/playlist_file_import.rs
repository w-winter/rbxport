//! Import Playlist: an M3U, M3U8 or PLS file from another player made into a
//! playlist, as rekordbox 7.3.0's Import Playlist does (`rbl_db::playlist_file`).

use std::sync::Arc;

use tauri::State;

use crate::commands::{announce_imported_playlist, blocking, write_imported_playlist};
use crate::dto::FolderPlaylistDto;
use crate::error::AppResult;
use crate::state::AppState;

/// One playlist file made into a playlist under `parent`, named after the
/// file and holding the files it lists, in its order: a file the library
/// holds is reused, one it does not is imported, and one listed twice is in
/// the playlist once, as every import that adds tracks leaves it. A listed
/// file that is not on this computer, or that
/// cannot be imported, is skipped and reported in `skipped`; a file that
/// cannot be read as a playlist makes nothing and comes back with
/// `folder: false`, why in `skipped`.
///
/// A same-named sibling, `replace`, `copy` and `at` work as they do for
/// `import_folder_playlist`, and the file is one transaction.
#[tauri::command]
pub async fn import_playlist_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, Arc<AppState>>,
    path: String,
    parent: String,
    replace: Option<String>,
    at: Option<u32>,
    copy: Option<bool>,
) -> AppResult<FolderPlaylistDto> {
    let writing = Arc::clone(&state);
    let report = blocking("import_playlist_file", move || {
        let file = std::path::PathBuf::from(&path);
        let mut report = FolderPlaylistDto {
            name: file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default(),
            renamed: None,
            replaced: None,
            playlist: None,
            conflict: None,
            folder: false,
            imported: 0,
            skipped: Vec::new(),
            tracks: Vec::new(),
            existing: 0,
            at,
        };
        let listed = match rbl_db::playlist_file::read(&file) {
            Ok(listed) => listed,
            Err(error) => {
                report.skipped.push(rbl_db::write::skipped_file(&file, &error.to_string()));
                return Ok(report);
            }
        };
        report.folder = true;
        let (present, absent): (Vec<_>, Vec<_>) = listed.files.into_iter().partition(|listed| listed.is_file());
        report.skipped.extend(absent.iter().map(|missing| rbl_db::write::skipped_file(missing, "not found")));
        report.skipped.extend(listed.remote.iter().map(|entry| format!("{entry}: not a file on this computer")));
        write_imported_playlist(&writing, &parent, &present, replace.as_deref(), copy.unwrap_or(false), &mut report)?;
        Ok(report)
    })
    .await?;
    announce_imported_playlist(app, state, &report).await?;
    Ok(report)
}
