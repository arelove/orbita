import json
import tomllib
from pathlib import Path

# Tauri checks these pairs when bundling, after the normal Cargo build.
npm = json.loads(Path("package-lock.json").read_bytes())["packages"]
cargo = tomllib.loads(Path("src-tauri/Cargo.lock").read_text(encoding="utf-8"))["package"]
for package in npm[""]["dependencies"]:
    if package == "@tauri-apps/api":
        crate = "tauri"
    elif package.startswith("@tauri-apps/plugin-"):
        crate = "tauri-" + package.split("/")[1]
    else:
        continue
    js = npm["node_modules/" + package]["version"]
    versions = [item["version"] for item in cargo if item["name"] == crate]
    if len(versions) != 1 or versions[0].split(".")[:2] != js.split(".")[:2]:
        raise SystemExit(f"Tauri version mismatch: {package} {js}, {crate} {versions}")
    print(f"{package} {js} matches {crate} {versions[0]}")
