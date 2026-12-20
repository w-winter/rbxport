//! The collection as rekordbox's XML, for `File › Export Collection in xml
//! format`: what another rekordbox, or anything that reads the format,
//! takes in.
//!
//! A `DJ_PLAYLISTS` document: every track of the library as a `TRACK` with
//! its tags as attributes, its beat grid as `TEMPO` entries and its cues as
//! `POSITION_MARK`s with their names and, on hot cues, their colours; and the
//! playlist tree as `NODE`s. An intelligent playlist is written as the tracks
//! its rule admits now, which is what rekordbox writes for one too. The
//! grids live in the analysis files, so the caller reads each as its track
//! is written: see [`XmlExtras::tempos`].

use std::collections::HashMap;
use std::fmt::Write as _;
use std::num::NonZeroU64;

use rbl_core::xml::escape;

use crate::{Cue, Library, Row, TrackSource};

/// rekordbox's `Colour` values for `ColorID` 1 to 8, in the palette's own
/// order (see `rbl_db::COLOR_NAMES`) [DOC: pyrekordbox's account of the format].
const COLOURS: [&str; 8] =
    ["0xFF007F", "0xFF0000", "0xFFA500", "0xFFFF00", "0x00FF00", "0x25FDE9", "0x0000FF", "0x660099"];

/// Read the committed keys together, since the index can predate analysis
/// that has already saved a new key. An empty value also overrides the index.
/// Zero has no unique match because the index also uses it for unreadable IDs.
pub fn read_committed_keys(db: &rbl_db::Library) -> rusqlite::Result<HashMap<u64, String>> {
    let mut query = db.connection().prepare(
        "SELECT c.ID, k.ScaleName FROM djmdContent c
         LEFT JOIN djmdKey k ON k.ID = c.KeyID WHERE c.rb_local_deleted = 0",
    )?;
    let mut keys = HashMap::new();
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let id = crate::load::text_or_default(row, 0)?;
        if let Ok(id) = id.parse::<NonZeroU64>() {
            keys.insert(id.get(), crate::load::text_or_default(row, 1)?);
        }
    }
    Ok(keys)
}

/// Each named cue's name, `djmdCue.Comment` by `djmdCue.ID`, read with the
/// keys: the index does not carry cue names.
pub fn read_cue_names(db: &rbl_db::Library) -> rusqlite::Result<HashMap<u32, String>> {
    let mut query = db.connection().prepare(
        "SELECT ID, Comment FROM djmdCue WHERE rb_local_deleted = 0 AND Comment IS NOT NULL AND Comment != ''",
    )?;
    let mut names = HashMap::new();
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        if let Ok(id) = crate::load::text_or_default(row, 0)?.parse::<u32>() {
            names.insert(id, crate::load::text_or_default(row, 1)?);
        }
    }
    Ok(names)
}

/// One `TEMPO` entry: where a stretch of the grid at one tempo starts, the
/// tempo, and that beat's number in its bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XmlTempo {
    pub start_ms: u32,
    pub bpm_x100: u16,
    /// 1 to 4, 1 the downbeat: rekordbox's `Battito`.
    pub beat: u8,
}

/// A grid as `TEMPO` entries: its first beat, and each beat where the tempo
/// changes. A track at one tempo is a single entry, as rekordbox writes it.
/// `beats` are (milliseconds, number in the bar, BPM x100), in order.
pub fn tempos_of(beats: impl IntoIterator<Item = (u32, u8, u16)>) -> Vec<XmlTempo> {
    let mut tempos: Vec<XmlTempo> = Vec::new();
    for (start_ms, beat, bpm_x100) in beats {
        if tempos.last().is_none_or(|last| last.bpm_x100 != bpm_x100) {
            tempos.push(XmlTempo { start_ms, bpm_x100, beat });
        }
    }
    tempos
}

/// What the export adds from beyond the index.
pub struct XmlExtras<'a> {
    /// Keys committed since the index was read, by track id. The export keeps
    /// the stored spelling either way.
    pub keys: &'a HashMap<u64, String>,
    /// Each named cue's name, by its id: see [`read_cue_names`].
    pub cue_names: &'a HashMap<u32, String>,
    /// A track's beat grid as `TEMPO` entries, read when the track is
    /// written; empty for a track without one.
    pub tempos: &'a dyn Fn(Row) -> Vec<XmlTempo>,
}

/// The whole indexed library as a document, from the index alone: no
/// committed keys, no cue names and no grids.
#[must_use]
pub fn export_xml(lib: &Library) -> String {
    export_xml_with(lib, &XmlExtras { keys: &HashMap::new(), cue_names: &HashMap::new(), tempos: &|_| Vec::new() })
}

/// The indexed tracks and playlists, with what `extras` adds to them.
#[must_use]
pub fn export_xml_with(lib: &Library, extras: &XmlExtras<'_>) -> String {
    let mut out = String::with_capacity(lib.len() * 400);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DJ_PLAYLISTS Version=\"1.0.0\">\n");
    out.push_str("  <PRODUCT Name=\"rbxport\" Version=\"");
    out.push_str(env!("CARGO_PKG_VERSION"));
    out.push_str("\" Company=\"rbxport\"/>\n");
    let _ = writeln!(out, "  <COLLECTION Entries=\"{}\">", lib.len());
    for row in 0..u32::try_from(lib.len()).unwrap_or(u32::MAX) {
        push_track(&mut out, lib, row, extras);
    }
    out.push_str("  </COLLECTION>\n  <PLAYLISTS>\n");
    push_tree(&mut out, lib);
    out.push_str("  </PLAYLISTS>\n</DJ_PLAYLISTS>\n");
    out
}

fn push_track(out: &mut String, lib: &Library, row: Row, extras: &XmlExtras<'_>) {
    let i = row as usize;
    let id = lib.ids.get(i).copied().unwrap_or(0);
    let key = extras.keys.get(&id).map_or_else(|| lib.key_name(row), String::as_str);
    let bpm = f64::from(lib.bpm_x100.get(i).copied().unwrap_or(0)) / 100.0;
    let colour = lib.color.get(i).copied().unwrap_or(0) as usize;
    let _ = write!(
        out,
        "    <TRACK TrackID=\"{id}\" Name=\"{}\" Artist=\"{}\" Album=\"{}\" Genre=\"{}\" Label=\"{}\" \
         TotalTime=\"{}\" Year=\"{}\" AverageBpm=\"{bpm:.2}\" DateAdded=\"{}\" Comments=\"{}\" \
         PlayCount=\"{}\" Rating=\"{}\" Tonality=\"{}\" Location=\"{}\"",
        escape(lib.title.get(i)),
        escape(lib.artist_name(row)),
        escape(lib.album_name(row)),
        escape(lib.genre_name(row)),
        escape(lib.label_name(row)),
        lib.length_sec.get(i).copied().unwrap_or(0),
        lib.year.get(i).copied().unwrap_or(0),
        escape(lib.date_added.get(i)),
        escape(lib.comment.get(i)),
        lib.play_count.get(i).copied().unwrap_or(0),
        u32::from(lib.rating.get(i).copied().unwrap_or(0)) * 51,
        escape(key),
        escape(&location(lib.folder_path.get(i))),
    );
    if let Some(hex) = colour.checked_sub(1).and_then(|c| COLOURS.get(c)) {
        let _ = write!(out, " Colour=\"{hex}\"");
    }
    let tempos = (extras.tempos)(row);
    let cues = lib.cues_of(row);
    if tempos.is_empty() && cues.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    for tempo in &tempos {
        let start = f64::from(tempo.start_ms) / 1000.0;
        let bpm = f64::from(tempo.bpm_x100) / 100.0;
        let _ = writeln!(out, "      <TEMPO Inizio=\"{start:.3}\" Bpm=\"{bpm:.2}\" Metro=\"4/4\" Battito=\"{}\"/>", tempo.beat);
    }
    for cue in &cues {
        push_cue(out, cue, extras.cue_names.get(&cue.id).map_or("", String::as_str));
    }
    out.push_str("    </TRACK>\n");
}

fn push_cue(out: &mut String, cue: &Cue, name: &str) {
    // `Num` -1 is a memory cue; a hot cue is its slot from 0. `Type` 0 is a
    // cue and 4 a loop, which also carries its `End`.
    let num = cue.hot_letter().map_or(-1, |letter| i32::from(letter as u8) - i32::from(b'A'));
    let start = f64::from(cue.position_ms) / 1000.0;
    let _ = write!(out, "      <POSITION_MARK Name=\"{}\"", escape(name));
    if cue.out_ms > cue.position_ms {
        let end = f64::from(cue.out_ms) / 1000.0;
        let _ = write!(out, " Type=\"4\" Start=\"{start:.3}\" End=\"{end:.3}\" Num=\"{num}\"");
    } else {
        let _ = write!(out, " Type=\"0\" Start=\"{start:.3}\" Num=\"{num}\"");
    }
    // A hot cue's colour as the device palette's RGB, which is what rekordbox
    // exports; 0 is none set.
    let rgb = (num >= 0 && cue.colour != 0).then(|| rbl_anlz::cue_colour(cue.colour)).flatten();
    if let Some([red, green, blue]) = rgb {
        let _ = write!(out, " Red=\"{red}\" Green=\"{green}\" Blue=\"{blue}\"");
    }
    out.push_str("/>\n");
}

/// The tree, depth-first in `Seq` order, folders as `Type="0"` and
/// playlists as `Type="1"` with their tracks.
fn push_tree(out: &mut String, lib: &Library) {
    let playlists = lib.playlists();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); playlists.len()];
    let mut roots: Vec<usize> = Vec::new();
    for index in 0..playlists.len() {
        match playlists.parent.get(index).copied() {
            Some(parent) if parent != crate::NO_ID && (parent as usize) < playlists.len() => {
                if let Some(bucket) = children.get_mut(parent as usize) {
                    bucket.push(index);
                }
            }
            _ => roots.push(index),
        }
    }
    let _ = writeln!(out, "    <NODE Type=\"0\" Name=\"ROOT\" Count=\"{}\">", roots.len());
    // Iterative with a visited set, as the tree command walks it: a corrupt
    // parent cycle must not recurse for ever.
    let mut visited = vec![false; playlists.len()];
    let mut stack: Vec<(usize, usize, bool)> = roots.iter().rev().map(|&i| (i, 3, false)).collect();
    while let Some((index, depth, closing)) = stack.pop() {
        let indent = "  ".repeat(depth);
        if closing {
            let _ = writeln!(out, "{indent}</NODE>");
            continue;
        }
        if visited.get(index).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(index) {
            *slot = true;
        }
        let name = escape(playlists.name(index));
        if playlists.is_folder(index) {
            let below = children.get(index).cloned().unwrap_or_default();
            let _ = writeln!(out, "{indent}<NODE Name=\"{name}\" Type=\"0\" Count=\"{}\">", below.len());
            stack.push((index, depth, true));
            for &child in below.iter().rev() {
                stack.push((child, depth + 1, false));
            }
        } else {
            let source = if playlists.is_smart(index) {
                TrackSource::SmartPlaylist(index)
            } else {
                TrackSource::Playlist(index)
            };
            // Read after the guard: `source_rows` takes the playlists lock.
            let rows = lib.source_rows_unlocked(&playlists, &source);
            let _ = writeln!(out, "{indent}<NODE Name=\"{name}\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">", rows.len());
            for row in rows {
                let _ = writeln!(out, "{indent}  <TRACK Key=\"{}\"/>", lib.ids.get(row as usize).copied().unwrap_or(0));
            }
            let _ = writeln!(out, "{indent}</NODE>");
        }
    }
    out.push_str("    </NODE>\n");
}

/// A path as rekordbox writes `Location`: `file://localhost` and the path
/// percent-encoded, `/` and the unreserved characters left as they are.
fn location(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 16);
    out.push_str("file://localhost");
    let path = path.replace('\\', "/");
    if !path.starts_with('/') {
        out.push('/');
    }
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn a_location_is_a_file_url_with_the_path_percent_encoded() {
        assert_eq!(location("/Users/me/Music/All U Need.mp3"), "file://localhost/Users/me/Music/All%20U%20Need.mp3");
        assert_eq!(location("C:\\Music\\x&y.mp3"), "file://localhost/C%3A/Music/x%26y.mp3");
        assert_eq!(location("/Müsic/♪.mp3"), "file://localhost/M%C3%BCsic/%E2%99%AA.mp3");
    }

    #[test]
    fn a_grid_is_its_first_beat_and_each_change_of_tempo() {
        assert_eq!(tempos_of([(25, 1, 12_800), (494, 2, 12_800), (963, 3, 12_800)]), vec![XmlTempo { start_ms: 25, bpm_x100: 12_800, beat: 1 }]);
        assert_eq!(
            tempos_of([(25, 1, 12_800), (494, 2, 12_800), (960, 3, 12_900), (1_425, 4, 12_900), (1_890, 1, 12_800)]),
            vec![
                XmlTempo { start_ms: 25, bpm_x100: 12_800, beat: 1 },
                XmlTempo { start_ms: 960, bpm_x100: 12_900, beat: 3 },
                XmlTempo { start_ms: 1_890, bpm_x100: 12_800, beat: 1 },
            ],
        );
        assert_eq!(tempos_of([]), Vec::new());
    }

    #[test]
    fn cue_names_hot_cue_colours_and_grids_survive_an_export_read_back() {
        use rbl_db::fixture::{self, track_id, Shape};
        use rbl_db::write::Writer;
        use rbl_db::xml::XmlLibrary;
        use rbl_db::{Library as Db, OpenMode};

        let dir = tempfile::tempdir().unwrap();
        let shape = Shape { tracks: 2, playlists: 1, tracks_per_playlist: 2, history_sessions: 0, ..Shape::default() };
        let location = fixture::build(dir.path(), shape).unwrap();
        let mut writer = Writer::open(location.clone(), dir.path().join("backups")).unwrap();
        writer.disable_automatic_backups();
        let track = track_id(1);
        let hot = writer.add_cue(&track, 1, 250).unwrap();
        writer.set_cue_comment(&hot, "intro <A>").unwrap();
        writer.set_cue_colour(&hot, Some(21)).unwrap();
        let memory = writer.add_cue(&track, 0, 1_500).unwrap();
        writer.set_cue_comment(&memory, "drop").unwrap();

        let reader = Db::open(location, OpenMode::ReadOnly).unwrap();
        let (indexed, _) = crate::load(&reader).unwrap();
        let names = read_cue_names(&reader).unwrap();
        let row = indexed.row_of(&track).unwrap();
        let grid = |at: Row| if at == row { tempos_of([(25, 1, 12_800), (960, 3, 12_900)]) } else { Vec::new() };
        let xml = export_xml_with(&indexed, &XmlExtras { keys: &HashMap::new(), cue_names: &names, tempos: &grid });
        assert!(xml.contains("<TEMPO Inizio=\"0.025\" Bpm=\"128.00\" Metro=\"4/4\" Battito=\"1\"/>"), "{xml}");
        assert!(xml.contains("<TEMPO Inizio=\"0.960\" Bpm=\"129.00\" Metro=\"4/4\" Battito=\"3\"/>"));

        // Read back as the importer reads a document: the names whole, the
        // hot cue's colour on the same palette entry, and the memory cue
        // without one.
        let read = XmlLibrary::parse(&xml);
        let exported = read.tracks.iter().find(|t| t.id == track).unwrap();
        let hot_mark = exported.cues.iter().find(|c| c.num == 0).unwrap();
        assert_eq!(hot_mark.name, "intro <A>");
        assert_eq!(hot_mark.rgb.map(rbl_anlz::cue_colour_nearest), Some(21));
        let memory_mark = exported.cues.iter().find(|c| c.num == -1).unwrap();
        assert_eq!((memory_mark.name.as_str(), memory_mark.rgb), ("drop", None));
    }

    #[test]
    fn xml_exports_committed_keys_with_the_same_indexed_rows_and_fields() {
        use rbl_db::fixture::{self, track_id, Shape};
        use rbl_db::write::{TrackField, Writer};
        use rbl_db::{Library as Db, OpenMode};

        let dir = tempfile::tempdir().unwrap();
        let shape = Shape { tracks: 4, playlists: 1, tracks_per_playlist: 4, history_sessions: 0, ..Shape::default() };
        let location = fixture::build(dir.path(), shape).unwrap();
        let mut writer = Writer::open(location.clone(), dir.path().join("backups")).unwrap();
        writer.disable_automatic_backups();

        let updated = track_id(1);
        let cleared = track_id(2);
        writer.ensure_detected_key("Ebm").unwrap();
        writer.ensure_detected_key("F#m").unwrap();
        writer.set_field(&updated, TrackField::Key, "Ebm").unwrap();
        writer.set_field(&cleared, TrackField::Key, "F#m").unwrap();

        let reader = Db::open(location, OpenMode::ReadOnly).unwrap();
        let (indexed, _) = crate::load(&reader).unwrap();
        let old_xml = export_xml(&indexed);
        assert!(old_xml.contains("Tonality=\"Ebm\""));
        assert!(old_xml.contains("Tonality=\"F#m\""));

        writer.ensure_detected_key("2A").unwrap();
        writer.set_field(&updated, TrackField::Key, "2A").unwrap();
        writer.set_field(&cleared, TrackField::Key, "").unwrap();
        writer.set_field(&updated, TrackField::Title, "Only the key is refreshed").unwrap();

        let inserted = writer.library().connection().execute(
            "INSERT INTO djmdContent (ID, KeyID, created_at, updated_at)
             SELECT '0', KeyID, created_at, updated_at FROM djmdContent WHERE ID = ?1",
            [&updated],
        ).unwrap();
        assert_eq!(inserted, 1);
        let keys = read_committed_keys(&reader).unwrap();
        assert!(!keys.contains_key(&0), "zero cannot identify an indexed track");
        let exported = export_xml_with(&indexed, &XmlExtras { keys: &keys, cue_names: &HashMap::new(), tempos: &|_| Vec::new() });
        let expected = old_xml.replace("Tonality=\"Ebm\"", "Tonality=\"2A\"")
            .replace("Tonality=\"F#m\"", "Tonality=\"\"");
        assert_eq!(exported, expected);

        let (refreshed, _) = crate::load(&reader).unwrap();
        let stable = export_xml(&refreshed);
        assert!(stable.contains("Tonality=\"2A\""));
        assert!(stable.contains("Only the key is refreshed"));
    }
}
