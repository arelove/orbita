# Contributing to Orbita

Start a branch from `main`. Describe the problem, your change and how you tested it.
For security reports, follow [SECURITY.md](SECURITY.md).

## Local checks

Install Node.js 24, npm, stable Rust and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Run these commands from the repository root.

```sh
npm ci
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

## Review checklist

For scanner changes, include a small synthetic directory tree and the expected sizes before and after a rescan. Note any filesystem-specific assumptions.

Keep unrelated formatting changes out of the pull request. Update any affected documentation.
