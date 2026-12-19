//! Playlist files from other players: M3U, M3U8 and PLS.
//!
//! The files rekordbox 7.3.0's Import Playlist reads: its picker offers
//! `*.m3u;*.m3u8;*.pls`, and `db::PlayListFileParser` has `parseM3U`,
//! `parseM3U8`, `parsePLS` and `convertURItoFilepath` [OBS static, macOS
//! arm64, `MainComponent::perform` @0x1009c3db0].
//!
//! - **M3U and M3U8:** one entry a line; blank lines and `#` lines
//!   (`#EXTM3U`, `#EXTINF`) are not entries.
//! - **PLS:** the `FileN=` lines, in the order of their numbers.
//!
//! An entry is a path, absolute or relative to the playlist file's folder,
//! or a `file://` address. Any other address (`http://…`) names no file on
//! this computer.

use std::path::{Path, PathBuf};

/// What a playlist file lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistFile {
    /// The files it names, absolute, in its order. A file named twice is
    /// here twice.
    pub files: Vec<PathBuf>,
    /// Its entries that name no file on this computer (a web address), as
    /// written.
    pub remote: Vec<String>,
}

/// Why a playlist file could not be read, worded to follow its name.
#[derive(Debug, thiserror::Error)]
pub enum PlaylistFileError {
    #[error("not an m3u, m3u8 or pls file")]
    Format,
    #[error("could not be read: {0}")]
    Io(#[from] std::io::Error),
}

enum Format {
    M3u,
    Pls,
}

/// Reads the playlist file at `path`, as its extension says it is.
pub fn read(path: &Path) -> Result<PlaylistFile, PlaylistFileError> {
    let extension = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    let format = match extension.as_deref() {
        Some("m3u" | "m3u8") => Format::M3u,
        Some("pls") => Format::Pls,
        _ => return Err(PlaylistFileError::Format),
    };
    let text = decoded(&std::fs::read(path)?);
    let folder = path.parent().unwrap_or(Path::new(""));
    let entries = match format {
        Format::M3u => m3u_entries(&text),
        Format::Pls => pls_entries(&text),
    };
    let mut listed = PlaylistFile::default();
    for entry in entries {
        match located(entry, folder) {
            Some(file) => listed.files.push(file),
            None => listed.remote.push(entry.to_owned()),
        }
    }
    Ok(listed)
}

/// UTF-8, less any byte-order mark. M3U names no encoding: an `.m3u` is in
/// whatever its writer's system used, so one that is not UTF-8 is read as
/// Latin-1, which keeps a Western European path's accents.
fn decoded(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
    }
}

fn m3u_entries(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect()
}

/// The `FileN=` values, in the order of N.
fn pls_entries(text: &str) -> Vec<&str> {
    let mut numbered: Vec<(u32, &str)> = text
        .lines()
        .filter_map(|line| {
            let (key, value) = line.trim().split_once('=')?;
            let key = key.trim();
            let number = key.get(..4).filter(|word| word.eq_ignore_ascii_case("file")).and_then(|_| key[4..].parse().ok())?;
            Some((number, value.trim()))
        })
        .filter(|(_, value)| !value.is_empty())
        .collect();
    numbered.sort_by_key(|&(number, _)| number);
    numbered.into_iter().map(|(_, value)| value).collect()
}

/// The file `entry` names, `None` for a web address.
fn located(entry: &str, folder: &Path) -> Option<PathBuf> {
    const FILE_SCHEME: &str = "file://";
    if entry.get(..FILE_SCHEME.len()).is_some_and(|scheme| scheme.eq_ignore_ascii_case(FILE_SCHEME)) {
        let rest = &entry[FILE_SCHEME.len()..];
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        return Some(PathBuf::from(percent_decoded(path)));
    }
    if entry.contains("://") {
        return None;
    }
    let path = Path::new(entry);
    Some(if path.is_absolute() { path.to_path_buf() } else { folder.join(path) })
}

/// `%XX` escapes as the bytes they stand for, read as UTF-8.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()))
            .flatten();
        if let Some(byte) = escaped {
            out.push(byte);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn read_bytes(name: &str, bytes: &[u8]) -> (tempfile::TempDir, Result<PlaylistFile, PlaylistFileError>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let read = read(&path);
        (dir, read)
    }

    #[test]
    fn an_extended_m3u_lists_its_files_in_order_relative_to_itself() {
        let text = "\u{feff}#EXTM3U\r\n#EXTINF:312,Artist - Title\r\n/Music/a.mp3\r\n\r\nsub/b space.flac\r\n# a note\r\n/Music/a.mp3\r\n";
        let (dir, read) = read_bytes("set.m3u8", text.as_bytes());
        let listed = read.unwrap();
        assert_eq!(
            listed.files,
            [PathBuf::from("/Music/a.mp3"), dir.path().join("sub/b space.flac"), PathBuf::from("/Music/a.mp3")],
        );
        assert_eq!(listed.remote, Vec::<String>::new());
    }

    #[test]
    fn file_addresses_are_decoded_and_web_addresses_set_apart() {
        let text = "file:///Users/me/Music/Caf%C3%A9%20Del%20Mar.mp3\nFILE://localhost/tmp/x%2Ay.wav\nhttps://radio.example/stream\n";
        let (_dir, read) = read_bytes("mix.M3U", text.as_bytes());
        let listed = read.unwrap();
        assert_eq!(listed.files, [PathBuf::from("/Users/me/Music/Café Del Mar.mp3"), PathBuf::from("/tmp/x*y.wav")]);
        assert_eq!(listed.remote, ["https://radio.example/stream"]);
    }

    #[test]
    fn an_m3u_that_is_not_utf8_is_read_as_latin1() {
        let (_dir, read) = read_bytes("old.m3u", b"/Music/Caf\xe9.mp3\n");
        assert_eq!(read.unwrap().files, [PathBuf::from("/Music/Café.mp3")]);
    }

    #[test]
    fn a_pls_lists_its_numbered_files_in_number_order() {
        let text = "[playlist]\nNumberOfEntries=3\nFile2=/Music/b.mp3\nTitle2=B\nfile10=/Music/c.mp3\nFile1 = /Music/a.mp3\nLength1=200\nVersion=2\n";
        let (_dir, read) = read_bytes("set.pls", text.as_bytes());
        assert_eq!(
            read.unwrap().files,
            [PathBuf::from("/Music/a.mp3"), PathBuf::from("/Music/b.mp3"), PathBuf::from("/Music/c.mp3")],
        );
    }

    #[test]
    fn another_kind_of_file_is_refused() {
        let (_dir, read) = read_bytes("set.txt", b"/Music/a.mp3\n");
        assert!(matches!(read, Err(PlaylistFileError::Format)));
    }
}
