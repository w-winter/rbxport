# About this fork

A fork of [chrisle/rbxport](https://github.com/chrisle/rbxport) that adds rekordbox-style deck controls, cue workflow tools and bug fixes. The original project keeps its feature set small by design, as its [project vision](https://github.com/chrisle/rbxport#project-vision) explains.

| Branch | Contents |
| --- | --- |
| `extended` | The original project plus every change below |
| `main` | The original project plus fixes meant to go upstream |

Built and tested on macOS only.

## Setup

1. Install the [desktop prerequisites](docs/development/getting-started.md#prerequisites), then build from `extended`:

   ```sh
   git switch extended
   pnpm install
   pnpm exec tauri build --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'
   ```

   The app is at `target/release/bundle/macos/rbxport.app`.

2. Turn off **Download updates** in Preferences › About. The built-in updater installs the original project's releases over this build.
3. Make a backup in Preferences › Backups before editing anything. Backups leave out audio files.
4. rbxport edits the rekordbox library directly. It writes only while rekordbox is closed and Library Protection is off. Library Protection is in Preferences › Advanced › Browse.

To update, pull `extended` and build again.

## Changes

### Decks and mixer

- **2 PLAYER layout.** Decks on either side of the mixer, with both detail waveforms across the top. The mixer has channel faders, continuous HIGH, MID and LOW knobs with kill buttons, and a per-deck A-GAIN switch that applies the track's stored auto gain.
- **BPM circle (2 PLAYER).** Drag it up or down to change the tempo. Double-click the BPM to type one, or the percentage to reset to 0%. Display Tempo slider swaps in a fader.
- **Grid editor (2 PLAYER)** fits the pad panel in three rows of six.
- **MASTER** on the master deck hands it to the other deck when that deck is playing a track with a beat grid.
- **Master Tempo** is remembered per deck across restarts.
- **Beat jump** offers 1Beat and 2Beats.
- **Overview scrubbing** is silent. Scrubbing the big waveform stays audible.
- **Full Browser** keeps the decks loaded and playing, and the load keys and deck keys keep working outside text fields. The Toggle the layout (decks and browse screen) shortcut switches between Full Browser and the last layout with decks. Give it a key in Preferences › Keyboard.
- **Deck tabs.** The cue list opens on HOT CUE. On INFO, click a star to rate the loaded track, or double-click the comment to edit it.

### Waveforms

- **Detail waveforms.** Blue and RGB are drawn from the track's audio levels in rekordbox's colours, so gradual changes such as slow builds show up.
- **Phrase overlay.** Preferences › View › Layout › Phrase (Enlarged Waveform) shows phrase blocks along the bottom of the big waveforms. Always show types of phrases adds their names.

### Library and playlists

- **Sort Items** on a folder sorts A to Z, Z to A, or by date modified or created, newest or oldest first.
- **Playlist › Import Playlist** reads m3u, m3u8 and pls files.
- **rekordbox XML export** includes cue names, hot cue colours and beat grids. **Import** keeps cue names and hot cue colours.
- **rekordbox xml section.** The rekordbox xml button on the left edge of the window opens it. Right-click its heading to choose an XML file, then right-click a folder or playlist to import it.
- **Preview keys.** Preview : Play/Stop (⌘P) previews the selected track from its start or stops it, and Preview : Skip (⌘[) moves the preview on 30 seconds. Both can be reassigned in Preferences › Keyboard.
- **Show/Hide Tree View.** Give it a key in Preferences › Keyboard › View. It hides the tree and its tabs so the track list takes their width, and shows them again on the same tab.
- **Show/Hide My Tag/Information.** Give it a key in Preferences › Keyboard › View. It closes the My Tag or Information window on the right, and opens whichever was last shown again.
- **Moving several playlists.** ⌘-click or Shift-click playlists and folders in the tree, then drag any of them to move them all together. Edit › Undo puts them all back.

### Cue workflow 

- **Track › Cue Tools** copies hot cues to memory cues or back, and replaces track comments with hot cue names, for example `A: intro, B: drop`. A memory cue already at a copied hot cue's position takes that hot cue's name and colour. **Replace Memory Cues with Hot Cues** deletes a track's memory cues first, keeping its memory loops, and leaves tracks without hot cues alone.
- **Preferences › Cues** has two options, both off by default:
  - **Automatically create and sync a memory cue for each hot cue.** The memory cue follows the hot cue's name, position and colour (the nearest of the 8 memory cue colours), and stays when the hot cue is deleted.
  - **Automatically replace track comments with hot cue comments** whenever a hot cue is named, reordered or deleted.
- **Track › Import Mixed In Key Cues** reads Mixed In Key 12's cue points for the selected tracks from its database. Each becomes a hot cue and a memory cue, lined up with the track's beat grid. Tracks that already have cues are skipped, unless the only cue is one on the first beat or first downbeat. **Import Mixed In Key Cues, Replacing Existing** deletes the track's hot cues and memory cues first and keeps its loops. Both need Mixed In Key 12 on macOS.

### Fixes

- The INFO tab shows a comment or rating edited elsewhere straight away. It used to need a restart.
- Double-clicking the BPM no longer hides the tempo slider. Only View › Layout › Media Player › Display Tempo slider shows or hides it.
- The tempo slider has its own column and no longer covers the waveform or the Q button.
- Releasing the big waveform after holding it, or after dragging back to the start point, no longer pauses a playing deck.
- BPM SYNC (Preferences › Advanced › Others) matches the tempo and no longer pulls the deck onto the master's beat.
- New playlists and folders go at the top of their folder.
- The track list's scrollbar moves to the information panel's left edge when the panel opens. It used to cover the panel.
- With tree track counts on (Preferences › View › Layout), All Tracks has a count too, counts have no brackets, and counts over 9,999 show as `9999+`.
- After a drag and drop, the first press on a track, an EQ knob or the BPM circle works. It used to take a second press.
- Switching from 2 PLAYER to Full Browser leaves deck B playing, as in rekordbox. It used to pause.
- rekordbox xml imports load the file's tags into new tracks, and, after asking, into tracks already in the collection.
- rbxport now flags edits to track information, hot cues and memory cues so rekordbox can update tracks already on a USB stick. For edits made before this fix, [run the one-off `mark-for-reexport` command](docs/user/usb-export.md#mark-earlier-edits-for-re-export), then use **Export Track** in rekordbox.
