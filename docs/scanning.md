# How Orbita scans a drive

[`scan.rs`](../src-tauri/src/scan.rs) builds an in-memory index with a parent ID per entry.
By default, Orbita scans several folders at a time. Sequential mode
uses a single directory at a time. Symlinks, Windows reparse points, special files
and nested Unix filesystems are excluded. The app reports unreadable paths and
keeps up to 100 examples. File sizes are logical bytes. Hard links, sparse or
compressed files, filesystem metadata and skipped paths can all make the sum
differ from the allocated space reported by the OS.

On Windows, automatic scans can reuse a cached index when the volume
and NTFS journal are accessible. Orbita checks that the drive, root folder and
journal match the snapshot and that the journal still covers the time since
the last scan. It rereads changed folders, folders it could not open before
and folders without a known ID. If the journal has gaps, reports hard link
changes or uses an unsupported format, Orbita runs a full scan.

The MFT option gets folder IDs from the NTFS Master File Table.
Orbita still reads file sizes and dates from the filesystem.
Orbita never creates a journal or elevates privileges. Use full mode to bypass
cached results. The separate pdu fallback requires a matching sidecar next to
the executable and limits its JSON to 256 MiB.

[`view.rs`](../src-tauri/src/view.rs) returns the selected folder, data for the chart, and up to 100 entries per request. [`SpaceMap.svelte`](../src/lib/components/SpaceMap.svelte) draws two levels of the folder tree and groups small items under **Other**. The list renders only the rows near the visible area. Exports read directly from the Rust index.

## Review and deletion

[`insights.rs`](../src-tauri/src/insights.rs) groups common build outputs and caches. Duplicate analysis
groups non-empty files by length, samples both ends, then compares SHA-256
of matching candidates. Hard links are grouped by filesystem identity.
Each report returns up to 2,000 rows. Totals are estimates for review.
No cleanup is automatic.

Trash operations require IDs from the active live scan. Orbita checks paths,
protected locations, links and changes before moving an item. It also checks
directory contents before a move, ignores nested selections and refreshes the
scan afterwards. A move to the trash may not release space until the trash is
emptied. Historical snapshots have no trash actions.

## Snapshots

Orbita stores paths, file metadata and compressed trees in `orbita.sqlite3`
in the application data directory. It imports old JSON history as metadata.
There are up to 50 entries and 512 MiB of compressed trees. Older entries
may keep only their summary. The database is local and unencrypted. Use
**History** to disable recording, remove snapshots or clear the database.

The live view compares complete scans with a snapshot about seven days old
when available, otherwise with the last complete scan. The history list
compares consecutive scans. An optional bell on a complete entry enables
growth checks roughly once a day while Orbita is running, including when
minimized. Clearing history also clears watches.

## External sources

WSL discovery lists installed distributions without starting them.
Opening an inactive distribution requires a separate start action.
The Linux view uses GNU `du` and `find`, omitting mounted Windows drives under
`/mnt`. The VHDX allocation on Windows is displayed separately. Docker uses
the local CLI and a local named pipe or Unix socket. It reports categories
and detailed output from `docker system df`. Neither environment is added
to local disk totals. Orbita does not prune images, remove volumes or compact
virtual disks.

[Back to Orbita](../README.md)
