//! A rekordbox xml import's tags: the document's for a new track, and, when
//! the DJ says so, for a track already in the library too.
//!
//! Every test builds its own encrypted library in a tempdir; nothing here can
//! reach an installed library.
#![allow(clippy::pedantic, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use rbl_db::fixture::{self, Shape};
use rbl_db::write::Writer;
use rbl_db::xml::{self, ImportTags, XmlLibrary};

struct Fixture {
    _dir: tempfile::TempDir,
    _audio: tempfile::TempDir,
    writer: Writer,
    file: PathBuf,
}

/// A library and one silent WAV, named `One.wav`, which carries no tags.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let location = fixture::build(dir.path(), Shape::default()).expect("build the fixture");
    let writer = Writer::open(location, dir.path().join("backups")).expect("open for writing");
    let audio = tempfile::tempdir().unwrap();
    let file = audio.path().join("One.wav");
    write_wav(&file);
    Fixture { _dir: dir, _audio: audio, writer, file }
}

fn write_wav(path: &Path) {
    let samples = 44_100_u32;
    let data_len = samples * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&44_100_u32.to_le_bytes());
    out.extend_from_slice(&88_200_u32.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.resize(44 + data_len as usize, 0);
    std::fs::write(path, out).unwrap();
}

/// A document holding the one track, with `attributes` on its `TRACK`.
fn document(file: &Path, attributes: &str) -> XmlLibrary {
    let location = format!("file://localhost{}", file.to_string_lossy().replace(' ', "%20"));
    XmlLibrary::parse(&format!(
        r#"<?xml version="1.0"?><DJ_PLAYLISTS Version="1.0.0"><COLLECTION Entries="1">
        <TRACK TrackID="1" {attributes} Location="{location}"/>
        </COLLECTION></DJ_PLAYLISTS>"#
    ))
}

const TAGS: &str = r#"Name="Freq-E" Artist="Blu:sh &amp; Georgia Bird" Album="Functions" Genre="Deep House" Label="Harmony" Comments="peak" Rating="204" Tonality="4A""#;

/// What the library shows for the track: title, artist, album, genre, label, comment, rating, key.
fn shown(f: &Fixture, id: &str) -> [String; 8] {
    f.writer.library().connection().query_row(
        "SELECT COALESCE(c.Title, ''),
                COALESCE((SELECT Name FROM djmdArtist WHERE ID = c.ArtistID), ''),
                COALESCE((SELECT Name FROM djmdAlbum WHERE ID = c.AlbumID), ''),
                COALESCE((SELECT Name FROM djmdGenre WHERE ID = c.GenreID), ''),
                COALESCE((SELECT Name FROM djmdLabel WHERE ID = c.LabelID), ''),
                COALESCE(c.Commnt, ''), CAST(COALESCE(c.Rating, 0) AS TEXT),
                COALESCE((SELECT ScaleName FROM djmdKey WHERE ID = c.KeyID), '')
         FROM djmdContent c WHERE c.ID = ?1",
        [id],
        |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?]),
    ).unwrap()
}

#[test]
fn a_new_track_takes_the_documents_title_artist_album_genre_and_label() {
    let mut f = fixture();
    let report = xml::import(&mut f.writer, &document(&f.file, TAGS), ImportTags::Document { existing: false }, &mut |_, _| {}).unwrap();
    assert_eq!(report.imported, 1);
    let id = &report.tracks[0].0;
    let [title, artist, album, genre, label, comment, rating, _] = shown(&f, id);
    assert_eq!([title, artist, album, genre, label], ["Freq-E", "Blu:sh & Georgia Bird", "Functions", "Deep House", "Harmony"]);
    assert_eq!((comment.as_str(), rating.as_str()), ("peak", "4"));
}

#[test]
fn an_itunes_style_import_keeps_a_new_tracks_own_tags() {
    let mut f = fixture();
    let report = xml::import(&mut f.writer, &document(&f.file, TAGS), ImportTags::Files, &mut |_, _| {}).unwrap();
    let [title, artist, ..] = shown(&f, &report.tracks[0].0);
    assert_eq!((title.as_str(), artist.as_str()), ("One", ""), "the file's name, as the file has no tags");
}

#[test]
fn a_track_already_here_is_left_alone_unless_its_tags_are_to_be_loaded() {
    let mut f = fixture();
    let id = f.writer.import_file(&f.file).unwrap();
    let before = shown(&f, &id);
    let report = xml::import(&mut f.writer, &document(&f.file, TAGS), ImportTags::Document { existing: false }, &mut |_, _| {}).unwrap();
    assert_eq!((report.imported, report.existing, report.tags_loaded), (0, 1, 0));
    assert!(report.tag_edits.is_empty());
    assert_eq!(shown(&f, &id), before);
}

#[test]
fn loading_tags_writes_the_documents_over_a_track_already_here_and_undoes_in_full() {
    let mut f = fixture();
    f.writer.ensure_detected_key("4A").unwrap();
    let id = f.writer.import_file(&f.file).unwrap();
    let before = shown(&f, &id);
    let report = xml::import(&mut f.writer, &document(&f.file, TAGS), ImportTags::Document { existing: true }, &mut |_, _| {}).unwrap();
    assert_eq!((report.existing, report.tags_loaded), (1, 1));
    assert_eq!(shown(&f, &id), ["Freq-E", "Blu:sh & Georgia Bird", "Functions", "Deep House", "Harmony", "peak", "4", "4A"]);

    for edit in report.tag_edits.iter().rev() {
        f.writer.undo_track_edit(edit).unwrap();
    }
    assert_eq!(shown(&f, &id), before);
}

#[test]
fn a_track_locked_against_analysis_keeps_its_key() {
    let mut f = fixture();
    f.writer.ensure_detected_key("4A").unwrap();
    f.writer.ensure_detected_key("5A").unwrap();
    let id = f.writer.import_file(&f.file).unwrap();
    f.writer.set_field(&id, rbl_db::write::TrackField::Key, "5A").unwrap();
    f.writer.set_analysis_lock(&id, true).unwrap();
    xml::import(&mut f.writer, &document(&f.file, TAGS), ImportTags::Document { existing: true }, &mut |_, _| {}).unwrap();
    let [title, .., key] = shown(&f, &id);
    assert_eq!((title.as_str(), key.as_str()), ("Freq-E", "5A"));
}

#[test]
fn empty_values_and_keys_the_library_does_not_know_leave_a_track_as_it_is() {
    let mut f = fixture();
    let id = f.writer.import_file(&f.file).unwrap();
    f.writer.set_field(&id, rbl_db::write::TrackField::Album, "Kept").unwrap();
    f.writer.set_comment(&id, "kept").unwrap();
    f.writer.set_rating(&id, 3).unwrap();
    let doc = document(&f.file, r#"Name="New" Artist="" Album="" Genre="" Comments="" Rating="0" Tonality="Q9""#);
    let report = xml::import(&mut f.writer, &doc, ImportTags::Document { existing: true }, &mut |_, _| {}).unwrap();
    assert_eq!(report.tags_loaded, 1);
    assert_eq!(shown(&f, &id), ["New", "", "Kept", "", "", "kept", "3", ""]);
}

#[test]
fn the_tracks_already_here_are_counted_before_anything_is_written() {
    let mut f = fixture();
    let doc = document(&f.file, TAGS);
    assert_eq!(xml::existing_tracks(&f.writer, &doc).unwrap(), 0);
    f.writer.import_file(&f.file).unwrap();
    assert_eq!(xml::existing_tracks(&f.writer, &doc).unwrap(), 1);
}
