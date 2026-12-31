# rbl-db

[Crate index](../README.md) · [Architecture](../../docs/development/architecture.md)

Opens the rekordbox SQLCipher master library, probes its schema, and provides library reads, edits, imports, and temporary fixture creation.

## Start here

Follow `LibraryLocation`, `OpenMode`, and `Library::open` in [`src/lib.rs`](src/lib.rs), then the operation-specific module. `rbl-index` loads its browse snapshot from this crate.

Read [`tests/writes.rs`](tests/writes.rs) for existing cases and expected behavior.
The [manifest](Cargo.toml) lists dependencies and feature flags.

## Code map

| File in `src/` | Responsibility |
| --- | --- |
| [`lib.rs`](src/lib.rs) | Location detection, connection opening, and write guards. |
| [`schema.rs`](src/schema.rs) | Schema support probing. |
| [`write.rs`](src/write.rs) | Library edits. |
| [`fixture.rs`](src/fixture.rs) | Temporary test library. |
| [`details.rs`](src/details.rs) | Track detail queries. |
| [`import.rs`](src/import.rs) | Import operations. |
| [`new_library.rs`](src/new_library.rs) | New library creation. |
| [`xml.rs`](src/xml.rs) | Rekordbox XML. |
| [`itunes.rs`](src/itunes.rs) | Music-library input. |
| [`export_info.rs`](src/export_info.rs) | Export bookkeeping. |

## Contracts and safety

Opening an installed library is real data access. Never use it for write tests: set `RB_LITE_TEST=1` and use `fixture::build` in a temporary directory. Read-write access is explicit and normally refused while rekordbox is running. Do not bypass those guards or document key material.

### How rekordbox detects edits on re-export

When a track is already on a USB device, rekordbox compares the collection's `TrackInfoUpdated` and `CueUpdated` values with the device's revisions. Updating `rb_local_usn` alone can leave the old comment or cues on the device. [OBS: static analysis of rekordbox 7.3.0.0379 for macOS arm64, `DatabaseMediator::overwrite_export`, `rekordboxDBController::updateTrackInfoUpdated` and `AppSyncDBController::modifyCueUpdated`.]

Each `Writer` connection installs [temporary triggers](src/write/export_revisions.sql) that increment the corresponding decimal revision in the edit's transaction. Undo and Redo also advance it because the user may have exported between edits. The triggers disappear when the writer closes. [Re-export tests](tests/rekordbox_export.rs) check the saved revisions and rollback on failure.

## Run focused checks

From the repository root:

```sh
RB_LITE_TEST=1 cargo test -p rbl-db
cargo clippy -p rbl-db --all-targets -- -D warnings
```

Follow the [test guide](../../docs/development/testing.md) for broader checks
and the [contribution guide](../../CONTRIBUTING.md) before preparing a change.

