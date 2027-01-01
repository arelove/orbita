<div align="center">

<img src="docs/images/icon.svg" width="400" alt="Orbita icon">

# Orbita

A fast, modern disk space analyzer for macOS, Windows, and Linux. Built with Rust and SvelteKit on top of Tauri v2.

Orbita visualizes your disk usage as an interactive sunburst chart, lets you drill into folders, move files to trash, and export scan results — all from a native desktop app with a minimal, transparent UI.

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-FFC131?logo=tauri)](https://tauri.app)
[![Svelte 5](https://img.shields.io/badge/Svelte-5.x-FF3E00?logo=svelte)](https://svelte.dev)
[![Rust](https://img.shields.io/badge/Rust-2021-CE422B?logo=rust)](https://www.rust-lang.org)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows)](https://github.com/arelove/orbita/releases)

</div>

---

## Features

- Explore a disk or folder using flat or raised SVG rings and a rectangular treemap. Small entries share a sector and stay individually searchable.
- Search the entire index by name or extension and filter by type, minimum size and modification age.
- Switch the interface language in the title bar. English is the default. Russian, Arabic (right-to-left) and Simplified Chinese are available. The choice persists locally. Native OS diagnostics and raw Docker CLI output keep their original language.
- Open **Free up space** for cache and build suggestions, a project breakdown and an optional duplicate scan. Review paths before moving anything to the system trash.
- Inspect WSL and Docker separately from the local disk. These views are read-only.
- Compare local snapshots, enable daily growth alerts for selected paths, or export the whole current tree as CSV or JSON.

## Requirements

- [Node.js](https://nodejs.org) 18+
- [Rust](https://rustup.rs) stable toolchain
- Tauri v2 prerequisites — see the [Tauri docs](https://v2.tauri.app/start/prerequisites/) for your OS

---

## Getting started

```bash
# Install Node dependencies
npm install

# Start in development mode (hot-reload)
npm run tauri dev

# Build for production
npm run tauri build
```

The dev server runs on port `9034`. Tauri picks it up automatically via `devUrl` in `tauri.conf.json`.

### pdu sidecar

The optional fallback scanner is `pdu` ([parallel-disk-usage](https://github.com/KSXGitHub/parallel-disk-usage)), shipped as a prebuilt sidecar binary for each platform. The binaries live in `src-tauri/bin/` and are declared in `tauri.conf.json`:

```json
"externalBin": ["bin/pdu"]
```

Prebuilt binaries are included for:

| Platform | File |
| --- | --- |
| Linux x86_64 | `pdu-x86_64-unknown-linux-gnu` |
| macOS x86_64 | `pdu-x86_64-apple-darwin` |
| Windows x86_64 MSVC | `pdu-x86_64-pc-windows-msvc.exe` |

To build them yourself, trigger the `Build pdu binaries` workflow in GitHub Actions (`.github/workflows/build-pdu.yml`), or run:

```bash
cargo install parallel-disk-usage --target <your-target> --root ./out
```

---

## How scans work

`src-tauri/src/scan.rs` builds an in-memory index with a parent ID per entry.
The default walker reads directories in bounded parallel batches. Sequential mode
uses a single directory at a time. Symlinks, Windows reparse points, special files
and nested Unix filesystems are excluded. The app reports unreadable paths and
keeps up to 100 examples. File sizes are logical bytes. Hard links, sparse or
compressed files, filesystem metadata and skipped paths can all make the sum
differ from the allocated space reported by the OS.

On Windows, automatic scans can reuse a cached index when the volume
and NTFS journal are accessible. Orbita checks the volume, root identity,
journal ID and valid USN range. It rereads changed, previously inaccessible and untracked directories. Journal gaps, hard-link changes and incompatible records trigger a regular walk. The MFT option reads directory references
from the volume and still obtains file metadata from the normal walker.
Orbita never creates a journal or elevates privileges. Use full mode to bypass
cached results. The separate pdu fallback requires a matching sidecar next to
the executable and limits its JSON to 256 MiB.

`view.rs` returns the selected folder, a bounded chart and up to 100 entries
per request. `SpaceMap.svelte` renders only the current projection. The list
mounts rows near the viewport. The chart uses two levels and retains the
remaining bytes as **Other**. Export streams from the Rust index.

### Review and deletion

`insights.rs` groups common build outputs and caches. Duplicate analysis
groups non-empty files by length, samples both ends, then compares SHA-256
of matching candidates. Hard links are grouped by filesystem identity.
Each report returns up to 2,000 rows. Totals are estimates for review.
No cleanup is automatic.

Trash operations require IDs from the active live scan. Orbita checks paths,
protected locations, links and changes before moving an item. It also checks
directory contents before a move, ignores nested selections and refreshes the
scan afterwards. A move to the trash may not release space until the trash is
emptied. Historical snapshots have no trash actions.

### Snapshots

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

### External sources

WSL discovery lists installed distributions without starting them.
Opening an inactive distribution requires a separate start action.
The Linux view uses GNU du and find, omitting mounted Windows drives under
/mnt. The VHDX allocation on Windows is displayed separately. Docker uses
the local CLI and a local named pipe or Unix socket. It reports categories
and detailed output from docker system df. Neither environment is added
to local disk totals. Orbita does not prune images, remove volumes or compact
virtual disks.

### Checks

```bash
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

On Windows, run these optional checks from the repository root. The drive
benchmark reads metadata across `C:\` and stores compressed snapshots in
an in-memory database. It reports both scan time and time including snapshot
storage. The live checks require an active local Docker engine and can start
the Ubuntu WSL distribution. The journal check creates and removes a probe
file in the system temporary directory.

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --release --lib benchmark_drive -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml --release --lib live_ -- --ignored --nocapture
```

## Generating icons

The app icon source is `icon.svg`. To regenerate all required sizes:

```bash
npx tauri icon icon.svg
```

This populates `src-tauri/icons/` with all formats required by macOS, Windows, Linux, and the Windows Store.

---

## Building release binaries

```bash
npm run tauri build
```

Release profile is configured for speed (`opt-level = 3`, `lto = true`, `strip = true`, `codegen-units = 1`).

---

## License

Apache-2.0 license
