//! A rekordbox XML file browsed in the tree, as rekordbox's own rekordbox xml
//! section shows one: a view of a folder's or a playlist's tracks, read from
//! the file each time it opens. Nothing here touches the library; importing
//! goes through [`crate::commands::import_xml_selected`].

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rbl_db::xml::{XmlLibrary, XmlTrack};
use rbl_index::device::{DeviceRow, DeviceView};
use tauri::State;

use crate::commands::blocking;
use crate::dto::{ViewHandleDto, ViewSpecDto};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::state::{sort_from_wire, AppState};

/// Reads and parses the file at `path`. A file with neither tracks nor
/// playlists is not one rekordbox wrote.
pub(crate) fn read(path: &str) -> AppResult<XmlLibrary> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        AppError::new(ErrorKind::NotFound, "That file could not be read.").with_detail(e.to_string())
    })?;
    let library = XmlLibrary::parse(&text);
    if library.tracks.is_empty() && library.nodes.is_empty() {
        return Err(AppError::new(ErrorKind::Malformed, "That is not a rekordbox xml file."));
    }
    Ok(library)
}

/// The track ids `node` shows: a playlist's own, a folder's every playlist's
/// below it once each, in order, or the whole collection for no node.
fn track_ids(library: &XmlLibrary, node: Option<usize>) -> Vec<String> {
    let Some(at) = node else {
        return library.tracks.iter().map(|track| track.id.clone()).collect();
    };
    let Some(first) = library.nodes.get(at) else { return Vec::new() };
    // The node itself, then what is below it: everything after it that sits
    // deeper, up to the next node at its depth or above.
    let below = library.nodes.iter().skip(at + 1).take_while(|node| node.depth > first.depth);
    let mut seen = HashSet::new();
    std::iter::once(first)
        .chain(below)
        .filter(|node| !node.folder)
        .flat_map(|node| node.track_ids.iter())
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect()
}

fn row(track: &XmlTrack, at: usize) -> DeviceRow {
    DeviceRow {
        // Its place in the list: a document's `TrackID` is the document's
        // own and means nothing to anything else. The row is the file's.
        id: u32::try_from(at).unwrap_or(u32::MAX),
        position: u32::try_from(at + 1).unwrap_or(u32::MAX),
        path: track.path.clone().unwrap_or_default(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        genre: track.genre.clone(),
        label: track.label.clone(),
        key: track.key.clone(),
        comment: track.comment.clone(),
        date_added: track.date_added.clone(),
        bpm_x100: track.bpm_x100,
        duration_sec: track.duration_sec,
        rating: track.rating,
        ..DeviceRow::default()
    }
}

/// Opens a view of `node`'s tracks in the file at `path`, ordered and
/// searched as `spec` says.
pub async fn open_view(
    state: &State<'_, Arc<AppState>>,
    path: String,
    node: Option<usize>,
    spec: &ViewSpecDto,
) -> AppResult<ViewHandleDto> {
    let handle = Arc::clone(state);
    let parsed = rbl_index::ViewSpec {
        source: rbl_index::TrackSource::Collection,
        sort: sort_from_wire(&spec.sort),
        descending: spec.descending,
        query: spec.query.clone(),
        filter: rbl_index::TrackFilter::default(),
    };
    let field = spec.search_field;
    blocking("open_view", move || {
        let library = read(&path)?;
        let by_id: HashMap<&str, &XmlTrack> = library.tracks.iter().map(|track| (track.id.as_str(), track)).collect();
        let rows = track_ids(&library, node)
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .enumerate()
            .map(|(at, track)| row(track, at))
            .collect();
        let (view_id, len, generation) = handle.open_device_view(DeviceView::open(rows, &parsed, field));
        Ok(ViewHandleDto { view_id, len, gen: generation, totals: None })
    })
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use rbl_db::xml::XmlNode;

    #[test]
    fn a_folder_shows_each_track_of_the_playlists_below_it_once_and_nothing_beside_it() {
        let node = |name: &str, folder: bool, depth: usize, ids: &[&str]| XmlNode {
            name: name.to_owned(),
            folder,
            depth,
            track_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
        };
        let library = XmlLibrary {
            tracks: ["1", "2", "3", "4"].iter().map(|id| XmlTrack { id: (*id).to_owned(), ..XmlTrack::default() }).collect(),
            nodes: vec![
                node("Sets", true, 0, &[]),
                node("Warm up", false, 1, &["2", "1"]),
                node("Inner", true, 1, &[]),
                node("Peak", false, 2, &["1", "3"]),
                node("Other", false, 0, &["4"]),
            ],
        };
        assert_eq!(track_ids(&library, Some(0)), ["2", "1", "3"]);
        assert_eq!(track_ids(&library, Some(3)), ["1", "3"]);
        assert_eq!(track_ids(&library, Some(4)), ["4"]);
        assert_eq!(track_ids(&library, None), ["1", "2", "3", "4"]);
        assert_eq!(track_ids(&library, Some(9)), Vec::<String>::new());
    }
}
