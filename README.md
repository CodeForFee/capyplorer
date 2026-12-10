<div align="center">

<img src="app/icons/icon.svg" width="96" alt="Capyplorer logo" />

# Capyplorer

**A fast, light file manager for Windows.**
Instant folders, Everything-style search, one-click conversions, and a clean, modern interface.

[![CI](https://github.com/CodeForFee/capyplorer/actions/workflows/ci.yml/badge.svg)](https://github.com/CodeForFee/capyplorer/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/CodeForFee/capyplorer?label=download)](https://github.com/CodeForFee/capyplorer/releases/latest)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

[Download](https://github.com/CodeForFee/capyplorer/releases/latest) · [Features](#features) · [Search syntax](#search-syntax) · [Build from source](#build-from-source)

</div>

---

## Why

File Explorer on Windows 11 is slow in ways you feel every day: folders that take seconds to open, a right-click menu that hangs, search that crawls, and a window that eats memory. Microsoft has traced most of it to work running on the UI thread (OneDrive, disk checks, network drives).

Capyplorer is built the other way around. **The interface never waits on the disk.**

| | File Explorer | Capyplorer |
|---|---|---|
| Opening a big folder | Blocks until the shell enumerates everything | Streams entries; first rows paint immediately, only visible rows exist in the DOM |
| Right-click menu | Loads every shell extension first (1–5 s reported) | Its own menu, instant |
| Search | Windows Search indexer, metadata scan | In-memory name index read from the NTFS MFT, updated live |
| Slow / offline drives | Can freeze the whole window | Probed in parallel with timeouts; only that tab waits |
| Online-only cloud files | Thumbnails can trigger downloads | Never touched until you open them |

## Features

**Browse**
- Tabs (drag to reorder, restored on launch) and a side-by-side split view
- List and grid views, real Windows icons and thumbnails, virtualized for folders with hundreds of thousands of items
- Breadcrumb address bar with path completion and `%downloads%`-style shortcuts; anything that isn't a path becomes a search
- Keyboard-first: type-ahead, arrows, `Backspace` up, `Ctrl+L`, `Ctrl+T`, `Ctrl+W`, `Ctrl+\`, and more
- Preview pane and **Quick Look** (`Space`): images including HEIC and camera RAW, video, audio, PDF, code with highlighting, Markdown, archives, fonts

**Search**
- Everything-style instant search across every drive, or scoped to the current folder
- Global hotkey **`Ctrl+Alt+Space`** opens search from any app
- Command palette `Ctrl+K` for every action

**Files**
- Copy/move queue with progress, speed, ETA, pause/resume and cancel
- Clear conflict handling (replace, skip, keep both, apply to all) and optional verify-after-copy
- **Undo / redo** (`Ctrl+Z` / `Ctrl+Y`) for copy, move, rename, delete and new items
- Batch rename with live preview (find/replace, regex, numbering templates, case)
- Clipboard and drag-and-drop interoperate with Explorer and every other app
- Recycle Bin view with restore

**Convert**
- **Press and hold a file** to open a radial menu, slide to a format, release. Or right-click → *Convert to*.
- Images: PNG, JPG, WebP, AVIF, ICO, BMP, TIFF, GIF (resize, quality, EXIF stripped, auto-rotated)
- PDF: merge, split into pages, images → PDF
- Archives: zip, 7z and tar.zst, create or extract
- Video and audio (MP4, WebM, GIF, MP3, M4A, FLAC, WAV, trim) through FFmpeg, downloaded only when you first need it, with checksum verification

**Tools**
- Disk space analyzer (zoomable treemap)
- Duplicate finder (size → partial hash → full hash)
- SHA-256 / XXH3 checksums

**Comfort**
- Light, dark and auto themes, Windows accent color, Mica backdrop
- English and Vietnamese interface (Settings → Language), switches instantly
- Lives in the tray, so it opens instantly
- Optional: open all folders (and `Win+E`) in Capyplorer, per user and fully reversible
- Signed automatic updates from GitHub Releases

## Install

1. Download **`Capyplorer_x.y.z_x64-setup.exe`** from the [latest release](https://github.com/CodeForFee/capyplorer/releases/latest).
2. Run it. Capyplorer checks for updates on start (*Settings → Updates*) and installs them in one click.

Requires Windows 10 or 11 (x64). The WebView2 runtime is already present on Windows 11 and installed automatically on Windows 10 if missing.

> **Instant search on every drive.** Out of the box, Capyplorer indexes your drives by walking them, which takes a few seconds per drive and needs no admin rights. In *Settings → Search → Make search instant*, you can install a tiny background service that reads file **names** straight from the NTFS Master File Table, the way Everything does. It asks for admin once and never reads file contents.

## Search syntax

| Query | Finds |
|---|---|
| `report final` | names containing both words, any order |
| `"report final"` | the exact phrase |
| `jpg\|png` | either word |
| `!tmp` or `-tmp` | excludes matches |
| `*.mp4`, `IMG_??.jpg` | wildcards on the whole name |
| `projects\ main` | a term with `\` matches the full path |
| `ext:pdf;docx` | by extension |
| `file:` / `folder:` | only files / only folders |
| `pic:` `video:` `audio:` `doc:` `zip:` `exe:` `code:` | by type |
| `size:>1gb`, `size:1mb..10mb`, `size:huge` | by size |
| `dm:today`, `dm:week`, `dm:>2024-01-01` | by modified date |
| `regex:^IMG_\d+` | regular expression |
| `~mnrs` | fuzzy (letters in order, e.g. *main.rs*) |

## Keyboard shortcuts

| Keys | Action | Keys | Action |
|---|---|---|---|
| `Ctrl+K` | Command palette | `Space` | Quick Look |
| `Ctrl+Alt+Space` | Search everywhere (global) | `F2` | Rename |
| `Ctrl+F` | Search this folder | `Del` / `Shift+Del` | Recycle / delete permanently |
| `Ctrl+L` | Edit address | `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Alt+←` `Alt+→` `Alt+↑` | Back, forward, up | `Ctrl+Shift+N` | New folder |
| `Ctrl+T` / `Ctrl+W` | New / close tab | `Ctrl+1` / `Ctrl+2` | List / grid |
| `Ctrl+\` | Split view | `Alt+P` | Preview pane |
| `Ctrl+H` | Show hidden files | `Alt+Enter` | Properties |

## Architecture

```mermaid
flowchart LR
  UI["ui/ · Svelte 5<br/>virtualized views, motion"] -- IPC commands / events --> APP["app/ · Tauri 2 shell<br/>thin command layer"]
  UI -- thumb:// preview:// --> APP
  APP --> FS[cp-fs<br/>streaming listing, watcher, tools]
  APP --> OPS[cp-ops<br/>job queue, conflicts, undo]
  APP --> IDX[cp-index<br/>name index, query engine]
  APP --> SHELL[cp-shell<br/>icons, clipboard, drag, WIC]
  APP --> CONV[cp-convert<br/>images, PDF, archives, FFmpeg]
  APP --> STORE[cp-store<br/>SQLite settings]
  IDX -. named pipe .-> SVC[cp-indexer-svc<br/>elevated MFT reader]
```

- **`crates/`** hold all the logic as plain Rust libraries with no Tauri dependency, so each is tested on its own (`cargo test --workspace`).
- **`app/`** only maps IPC calls to those crates and streams results through channels and events.
- **`ui/`** renders. Lists are virtualized; thumbnails and icons are fetched lazily through custom protocols and cached by the WebView.
- Every shell/COM call runs on dedicated STA worker threads, so a slow shell extension can never block the window.

## Build from source

Prerequisites: [Rust](https://rustup.rs) (stable, MSVC), [Node.js](https://nodejs.org) 22+, [pnpm](https://pnpm.io), and the Visual Studio C++ build tools.

```powershell
git clone https://github.com/CodeForFee/capyplorer.git
cd capyplorer
pnpm install
pnpm --dir ui install
pnpm dev        # run with hot reload
pnpm test       # Rust test suite
pnpm build      # signed installer in target/release/bundle (needs the signing key)
```

Benchmark the search engine against a real drive:

```powershell
cargo run --release -p cp-index --example bench -- C: "*.dll" "ext:jpg;png" report
```

## Releasing

Releases are built and published by GitHub Actions ([`release.yml`](.github/workflows/release.yml)):

```powershell
pnpm release 0.2.0   # bumps every version, commits, tags v0.2.0 and pushes
```

The workflow builds the NSIS installer, signs the update with the `TAURI_SIGNING_PRIVATE_KEY` repository secret, and attaches `latest.json`. Installed copies pick it up from `releases/latest`.

## Privacy

Capyplorer has no telemetry and no account. It only connects to the internet to check GitHub for updates (can be turned off) and, if you ask for video conversion, to download FFmpeg from gyan.dev after showing you the source and size.

## License

[MIT](LICENSE) © CodeForFee
