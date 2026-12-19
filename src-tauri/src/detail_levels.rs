//! The levels a deck draws its blue and RGB details from.
//!
//! rekordbox's `PWV5` and `PWV3` keep each point's peak squared into five
//! bits, so anything 15 dB under the track's loudest peak is stored as 0, and
//! a pad under the drums barely moves what is. rekordbox's own detail draws
//! from the audio instead (docs in `src/canvas/waveform.ts`, `levelHeight`),
//! so this reads the same peaks from the file, on the same points as those
//! tags, before they are squared.

use std::sync::Arc;

use tauri::State;

use crate::commands::blocking;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::state::AppState;

/// [`rbl_analysis::wave_creator::Waves::detail_levels`] for a track's audio,
/// as little-endian `u16`s: point for point with its `PWV5` and `PWV3`, from
/// the same decode onto rekordbox's timeline that writes them. Empty when the
/// track has no audio to open. Decodes the whole file (about 1.5 s for a
/// nine-minute MP3), so the window caches the result per track.
#[tauri::command]
pub async fn track_detail_levels(
    state: State<'_, Arc<AppState>>,
    track_id: String,
) -> AppResult<tauri::ipc::Response> {
    let library = state.library()?;
    let state = Arc::clone(&state);
    blocking("track_detail_levels", move || {
        let Some(path) = library.current_audio_path_of(&track_id) else {
            return Ok(Vec::new());
        };
        let path = crate::device_library::openable(&state, &track_id, path);
        if !path.is_file() {
            return Ok(Vec::new());
        }
        let started = std::time::Instant::now();
        let mut stream = rbl_audio::MonoStream::open(&path).map_err(|e| {
            AppError::new(ErrorKind::Malformed, "That file could not be decoded.").with_detail(e.to_string())
        })?;
        let mut creator = rbl_analysis::wave_creator::WaveCreator::new(stream.sample_rate());
        if let Some(frames) = stream.expected_frames() {
            creator.reserve(frames);
        }
        while let Some((_, frames)) = stream.next_frames() {
            creator.push(frames);
        }
        let levels = creator.finish().detail_levels;
        tracing::debug!(track = %track_id, points = levels.len(), elapsed_ms = started.elapsed().as_millis(), "detail levels read");
        Ok(levels.iter().flat_map(|level| level.to_le_bytes()).collect())
    })
    .await
    .map(tauri::ipc::Response::new)
}
