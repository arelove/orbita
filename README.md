<div align="center">

<img src="docs/images/icon.svg" width="88" alt="">

# Orbita

Orbita shows you what's taking up disk space and which folders are growing.

**[Download Orbita for Windows, macOS, or Linux](https://github.com/arelove/orbita/releases/latest)**

[![Release downloads](https://img.shields.io/github/downloads/arelove/orbita/total?label=downloads&color=286857)](https://github.com/arelove/orbita/releases)

</div>

![Orbita's 3D disk map with Projects selected and a list of folder sizes and changes](docs/images/disk-map.png)

In this sample scan, **Projects** grew by 12.25 GiB in a week. Select a folder on the map to see its path, then select it again to look inside. Switch between 2D, 3D, and the treemap without rescanning.

## What can I remove?

To find old archives, search for `.zip` and set the filters to **From 1 GiB** and **365+ days**. Orbita searches the entire scan, even when you're looking inside a single folder.

**Free up space** lists build folders, package caches, and other items worth checking. Open **Duplicates** to compare file contents. Orbita only moves items to the trash after you confirm your selection.

| Folder sizes | Cleanup suggestions |
| :---: | :---: |
| [![Treemap showing ten folders sized by disk usage](docs/images/treemap.png)](docs/images/treemap.png) | [![Four build and cache folders with advice on what to check before removal](docs/images/cleanup.png)](docs/images/cleanup.png) |

## Check WSL and Docker

Open **WSL** on Windows to browse a Linux distribution. Orbita shows both the space used inside Linux and the size of its virtual disk on the host. The **Docker** tab shows images, containers, volumes, and build cache for your local engine. Both views are read-only.

| Ubuntu on WSL 2 | Docker storage |
| :---: | :---: |
| [![2D map of Ubuntu folders alongside the size of the virtual disk](docs/images/wsl.png)](docs/images/wsl.png) | [![Docker usage by category with estimated reclaimable space](docs/images/docker.png)](docs/images/docker.png) |

## Compare scans

Open **History** to revisit a scan or set a growth alert for a folder. On Windows, Orbita can use the NTFS change journal to refresh a saved scan without reading every folder again. You can export the current scan as CSV or JSON.

Snapshots include paths, sizes, and modification dates. Orbita stores them locally in an unencrypted database. You can turn off recording or clear saved scans in **History**.

## Which file should I download?

| System | Package |
| --- | --- |
| Windows x64 | EXE or MSI installer. For the portable ZIP, extract both `orbita.exe` and `pdu.exe` into the same folder. |
| macOS | `aarch64` DMG for Apple Silicon or `x64` DMG for Intel |
| Linux x64 | AppImage, DEB, or RPM |

Use the language menu in the title bar to switch between English, Russian, Arabic, and Simplified Chinese.

[How scanning works](docs/scanning.md) · [Build and test Orbita](docs/development.md) · [Apache 2.0 license](LICENSE)

[Contributing](CONTRIBUTING.md) · [Security reports](SECURITY.md)
