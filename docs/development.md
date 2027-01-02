# Build and test Orbita

Orbita uses Rust, SvelteKit, and Tauri 2. Install [Node.js](https://nodejs.org) 24, [stable Rust](https://rustup.rs), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your operating system. Run the commands below from the repository root.

## Prepare the fallback scanner

Tauri bundles [pdu](https://github.com/KSXGitHub/parallel-disk-usage) as a sidecar even if you only use the built-in scanner. The repository includes binaries in [src-tauri/bin](../src-tauri/bin) for Linux x64, Windows x64, and Intel Macs.

On Apple Silicon, build the ARM binary before starting Tauri or running the Rust tests.

```bash
cargo install parallel-disk-usage --version 0.24.0 --locked --target aarch64-apple-darwin --root ./target/pdu
cp target/pdu/bin/pdu src-tauri/bin/pdu-aarch64-apple-darwin
```

The [Build pdu binaries workflow](../.github/workflows/build-pdu.yml) can also build the sidecar for all four targets. Tauri expects the filename to include the Rust target triple, with an additional `.exe` suffix on Windows.

## Run locally

```bash
npm ci
npm run tauri dev
```

The development server listens on port `9034`. Tauri reads the URL from [tauri.conf.json](../src-tauri/tauri.conf.json).

## Checks

```bash
npm run check
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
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

## Build a release

```bash
npm run tauri build
```

The [release workflow](../.github/workflows/release.yml) packages Windows x64, Linux x64, and both Mac architectures. It creates a draft with the packages and a SHA-256 checksum file. A manual run on `main` uses the version in the app configuration as the tag.

## Regenerate icons

```bash
npx tauri icon docs/images/icon.svg
```

The generated icons go in `src-tauri/icons/`.

[Back to Orbita](../README.md)
