# Wispwall

**Beautiful wallpapers. Smarter performance. Zero unnecessary bloat.**

A lightweight, modern wallpaper engine alternative for Windows 10/11 (x64), built in
Rust. Wispwall manages your own wallpaper collection (images, GIFs and videos) and
applies them with the smallest possible resource footprint.

> Formerly `Wallpaper-Light`. The project is being rebuilt from the ground up as
> Wispwall; the old LiteWall experiment lives in a separate repository.

## Status (v0.5.0 – Phases 1–5 implemented)

Honest status, updated as work lands. "Implemented" means the code exists;
"tested" says where it has actually been verified.

| Feature | Status | Verified |
|---|---|---|
| Rust workspace + core architecture | Implemented | Compiles on Linux (dev machine) |
| Settings model, validation, atomic persistence | Implemented | Unit tested |
| SQLite wallpaper library (search, sort, filters, favorites) | Implemented | Unit tested |
| Import files / folders / drag-and-drop | Implemented | Unit tested (files, folders, duplicates, corrupt files) |
| Thumbnail generation (512 px JPEG cache) | Implemented | Unit tested |
| Duplicate detection (BLAKE3 content hash) | Implemented | Unit tested |
| Static wallpaper apply (Win32) | Implemented | Compiles on Windows CI; **not yet run on Windows hardware** |
| Windows app build (`wispwall.exe`) | Implemented | GitHub Actions windows-latest: tests + Clippy + release build green |
| React + TypeScript control panel | Implemented | Typechecked + built |
| Animated GIF wallpapers (native host) | Implemented | Windows CI compiles; handles both the classic and the Windows 11 24H2 desktop layout; **not yet run on Windows hardware** |
| Video wallpapers (Media Foundation decode) | Implemented | Windows CI compiles; **not yet run on Windows hardware** |
| Playback controls (pause/resume/stop, FPS cap) | Implemented | Protocol + pacing unit tested |
| Performance modes (Battery Saver / Balanced / Performance) | Implemented | Policy unit tested |
| Fullscreen detection + auto pause | Implemented | Policy unit tested; Win32 query compiles on Windows CI |
| Adaptive FPS under system/host load | Implemented | Policy unit tested |
| Static fallback (cached frame, auto restore) | Implemented | Windows CI compiles; **not yet run on Windows hardware** |
| Performance dashboard (host status) | Implemented | UI typechecked; values come from the host process |
| Collections + playlists (rotation, random/sequential) | Implemented | Unit tested; UI typechecked |
| Profiles (Gaming / Study / Normal / Custom) | Implemented | Unit tested |
| Multi-monitor (per-monitor static, all-monitor live) | Implemented | Windows CI compiles; **not yet run on Windows hardware** |
| System tray + close-to-tray | Implemented | Windows CI compiles; not yet run on Windows hardware |
| Start with Windows (HKCU Run) | Implemented | Windows CI compiles; not yet run on Windows hardware |
| NSIS installer + portable zip | Implemented | Built by CI on every run |
| Audio for video wallpapers | Not yet | Media engine audio output – later increment |

## Architecture

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full design and decision log.
Short version:

- **`crates/core` (`wispwall-core`)** – settings, SQLite library, importer, Windows
  integration. No UI framework dependency, so it compiles and tests everywhere.
- **`src-tauri`** – Tauri 2 shell: commands, state, window. Built and verified on
  GitHub's Windows runners.
- **`src`** – React 19 + TypeScript + Vite control panel with plain CSS.

Live wallpaper rendering (Phase 2) will be a separate native Rust host process with
GPU decode – never a WebView – so idle cost stays near zero.

## Development

Prerequisites: Rust (stable), Node.js 20+, pnpm, and on Windows the WebView2 runtime
and MSVC build tools.

```sh
pnpm install
pnpm tauri dev        # run the desktop app (Windows)
pnpm build            # typecheck + build the frontend
cargo test -p wispwall-core -p wispwall-host   # core logic tests (any OS)
```

## CI

`.github/workflows/ci.yml` runs on every push:

- **Frontend job** (ubuntu): installs, typechecks and builds the UI.
- **Windows job** (windows-latest): runs core tests, Clippy, and produces
  `wispwall.exe` as a downloadable artifact.

## Troubleshooting

A live wallpaper is drawn by a separate process, `wispwall-host.exe`, which must
sit next to `wispwall.exe`. If a GIF or video wallpaper does not appear, Wispwall
shows the host's error when you click Apply, and the host writes a log to
`%APPDATA%\com.wispwall.app\logs\host.log`.

The first lines of every run say how the host found the desktop:

- `desktop layout WorkerW` – Windows 10 and Windows 11 up to 23H2. The wallpaper
  window is a child of the WorkerW behind the icons.
- `desktop layout Progman` – Windows 11 24H2 and later. The shell no longer has a
  top-level WorkerW, so the wallpaper window is a *layered* child of Progman,
  placed directly below the icons.
- `cannot find the desktop window` – Explorer is not running or has not finished
  starting; the host retries for 15 seconds first.

If something is wrong, attach that log to an issue together with your Windows
version.

Wispwall restores your last live wallpaper when it starts, and "Start with
Windows" launches it minimized to the tray.

## Roadmap

1. **Phase 1 – Foundation** – architecture, library, import, static wallpapers, settings, UI. *(done)*
2. **Phase 2 – Live wallpapers** – GIF/video playback, hardware decode, playback controls. *(done; audio pending)*
3. **Phase 3 – Smart performance** – fullscreen detection, resource-aware FPS, static fallback. *(done)*
4. **Phase 4 – Advanced** – multi-monitor, playlists, profiles, collections, tray, startup. *(done)*
5. **Phase 5 – Polish** – UI refinement, benchmarks, installer, portable build, docs. *(installer + portable + docs done; hardware benchmarks pending)*

Remaining known work: audio for video wallpapers, on-hardware verification
(`docs/TESTING.md`), and measured performance numbers (`PERFORMANCE.md`).

## License

No license has been chosen yet. All rights reserved by the author until one is.
