# Wispwall Architecture

> **Wispwall** — Beautiful wallpapers. Smarter performance. Zero unnecessary bloat.
>
> A lightweight, modern wallpaper engine alternative for Windows 10/11 (x64).

This document records the architecture and the important technology decisions. It is
updated as phases are implemented. Claims about implementation status live in the
README status table, not here.

---

## 1. Product shape

Wispwall replaces the static desktop background with user-owned static images, GIFs
and video wallpapers, and it does so more cheaply than the alternatives. Three
properties drive every decision:

1. **Idle must be cheap.** When nothing moves, nothing should run.
2. **User files are sacred.** Imported wallpapers are referenced in place, never
   moved, renamed or modified.
3. **Behavior is observable.** Features are only "done" when built *and* verified;
   performance numbers are only published when measured on real hardware.

## 2. Stack and why

| Layer | Choice | Rationale |
|---|---|---|
| Core logic | **Rust (workspace `wispwall-core`)** | Memory safety, no GC pauses, tiny footprint, portable unit-testing without the UI stack. |
| Desktop shell / UI | **Tauri 2** | Uses the OS WebView2 runtime instead of shipping Chromium (Electron ships ~150 MB+ and multiple processes). Provides the tray, single instance, updater, bundling and IPC we need while keeping the control panel small. |
| Frontend | **React 19 + TypeScript + Vite** | Fast dev loop, strict typing against the IPC contract, and a large UI ecosystem without runtime weight beyond React itself. |
| Styling | **Plain CSS with custom properties** | A full UI framework is unnecessary weight for this app; a design-token CSS file gives theming (dark/light) with zero runtime cost. |
| Persistence | **SQLite via `rusqlite` (bundled)** | Embedded, transactional, handles hundreds+ of wallpapers with indexed queries. Bundled SQLite removes a runtime dependency on Windows. |
| Settings | **Versioned JSON with atomic writes** | Small, human-readable, easy to migrate; written to a temp file then renamed so a crash cannot corrupt it. |
| Media decode | **`image` crate (pure Rust)** for stills/GIF frames; **hardware video decode** (Media Foundation) in Phase 2 | Pure Rust keeps the build simple for images; video must use hardware acceleration, which is a Windows-native job. |
| Windows integration | **`windows` crate (Win32) + `winreg`** | First-party bindings to the actual system APIs; no shelling out to PowerShell for wallpaper changes. |
| Duplicates | **BLAKE3 content hashes** | Fast, parallelizable, collision-resistant; hashing beats comparing (path, size, mtime) heuristics. |

### Why not a web-based wallpaper renderer?
The live wallpaper itself must never be a WebView. Rendering GIF/video frames in
WebView2 would burn CPU and memory exactly where we must be cheapest. The wallpaper
host (Phase 2) is a native Rust layered window with GPU video decode. Tauri/React is
**only** the control panel.

### Why not Electron?
Electron would ship a whole Chromium plus Node runtime for what is a settings app.
WebView2 already exists on Windows 10/11.

## 3. Process model

```
┌─────────────────────────────┐        ┌──────────────────────────────┐
│ Control panel (Tauri)       │  IPC   │ Wallpaper host (native Rust) │
│ React UI + wispwall-core    │◄──────►│ Phase 2: layered window,     │
│ settings • library • tray   │        │ GPU video/GIF playback,      │
└─────────────────────────────┘        │ fullscreen/CPU awareness     │
                                      └──────────────────────────────┘
```

- Phase 1 ships only the control panel. Static wallpapers are applied through the
  native Windows mechanism, so no host process is needed.
- Phase 2 introduces the host process for animated/video wallpapers. It is a plain
  Rust binary (no WebView) and the control panel talks to it through a small
  local IPC (named pipe), not through the window UI.
- The host is event-driven: playback pauses when covered by a fullscreen app or when
  the system is under load, per the performance policy in `wispwall-core`.

## 4. Workspace layout

```
wispwall/
├─ Cargo.toml                # Rust workspace
├─ crates/core/              # wispwall-core: no Tauri dependency
│  └─ src/
│     ├─ settings.rs         # AppSettings, defaults, validation, atomic JSON I/O
│     ├─ library.rs          # SQLite schema + wallpaper queries
│     ├─ importer.rs         # file/folder import, hashing, thumbnails, validation
│     ├─ wallpaper/          # Windows integration
│     │  ├─ mod.rs
│     │  └─ windows.rs       # static wallpaper apply (Win32 + registry style)
│     └─ error.rs            # AppError shared by core and commands
├─ src-tauri/                # Tauri shell: commands, state wiring, capabilities
├─ src/                      # React + TypeScript control panel
└─ docs/                     # Architecture, decisions, phase notes
```

`wispwall-core` deliberately has no dependency on Tauri so it compiles and tests on
any platform (Linux/macOS CI, Windows CI) and stays reusable if the shell is ever
replaced.

## 5. Data model (Phase 1)

```sql
PRAGMA journal_mode = WAL;      -- concurrent reads, crash-safe
PRAGMA user_version = 1;        -- future migrations are additive

CREATE TABLE wallpapers (
  id           INTEGER PRIMARY KEY,
  path         TEXT NOT NULL UNIQUE,   -- absolute path, originals never touched
  hash         TEXT NOT NULL UNIQUE,   -- BLAKE3 of the content
  name         TEXT NOT NULL,
  kind         TEXT NOT NULL,          -- static | animated | video
  ext          TEXT NOT NULL,
  width        INTEGER,
  height       INTEGER,
  file_size    INTEGER NOT NULL,
  thumb_path   TEXT,                  -- cached thumbnail (app data dir)
  favorite     INTEGER NOT NULL DEFAULT 0,
  added_at     INTEGER NOT NULL,       -- unix ms
  last_used_at INTEGER
);

CREATE INDEX idx_wallpapers_kind ON wallpapers(kind);
CREATE INDEX idx_wallpapers_added ON wallpapers(added_at);
```

Collections, playlists, profiles and monitors are additive migrations in later
phases; no destructive migration is ever required.

Settings live in `%APPDATA%\com.wispwall.app\settings.json` (versioned with
`version`), the database and thumbnails next to it. Both are inside the user profile;
no administrator rights are needed.

## 6. Import pipeline

```
inputs (files ▸ folders ▸ drag&drop)
   └─ walk folders (walkdir, no symlink following)
      └─ filter by supported extension
         └─ canonicalize path ── already known? skip
            └─ BLAKE3 hash ──── duplicate content? skip
               └─ validate + read dimensions (image crate)
                  └─ generate 512px thumbnail (app data cache)
                     └─ INSERT row → returned to UI
```

Guarantees: original files are never moved/modified; duplicates are detected by
content, not name; corrupt files are reported per-file instead of aborting the
batch; missing files later are detected at read time and can be relocated.

## 7. Windows integration strategy

| Feature | Mechanism | Phase |
|---|---|---|
| Static wallpaper | `SystemParametersInfoW(SPI_SETDESKWALLPAPER)` + wallpaper style via HKCU registry | 1 |
| Per-monitor static | `IDesktopWallpaper` COM interface | 4 |
| Animated/video wallpaper | Layered window parented behind desktop icons (`WorkerW`), GPU decode | 2 |
| Fullscreen detection | `SHQueryUserNotificationState` (cheap, event-driven) | 3 |
| CPU/memory awareness | `GetSystemTimes` / `GlobalMemoryStatusEx` at low frequency | 3 |
| Monitor detection | `EnumDisplayMonitors` + `GetMonitorInfoW` | 4 |
| Startup integration | HKCU `Run` key | 4 |

Phase 1 uses the native static path: Windows itself draws the wallpaper, so the
idle cost is **zero processes**.

## 8. Performance policy (target)

- Event-driven, never busy-wait: timers and Win32 notifications, not polling loops.
- Pause rendering when the wallpaper is covered or a fullscreen app is active.
- FPS budget: 15/24/30/60, user-selected; automatic reduction under load (Phase 3).
- Thumbnails decoded at 512px and cached; the UI loads them lazily.
- No telemetry, no network calls; everything stays local.

## 9. Testing strategy

- **Unit tests** in `wispwall-core`: settings validation/migration, SQLite queries,
  import classification, thumbnail naming, error mapping. These run anywhere.
- **Windows-only checks** in CI (`windows-latest`): the full Tauri shell compiles,
  Clippy is clean, and the packaged binary is produced.
- **Manual hardware checks** (documented in `PERFORMANCE.md` when numbers are
  published): real GPU/CPU measurements on Windows hardware. CI is not a valid
  performance benchmark.
- Feature status is tracked honestly: implemented / tested / partial / not yet.

## 10. Decisions log

| Date | Decision | Reason |
|---|---|---|
| 2026-12-17 | Renamed project from Wallpaper-Light to **Wispwall** | Unique name across GitHub, npm and the web after checking Wallume, Wallsmith, Havenwall, Driftwall, Periwall, Wallux, Lumenwall, etc. |
| 2026-12-17 | Keep Tauri 2 + React as suggested stack | Best maintainability/weight trade-off; wallpaper rendering stays native |
| 2026-12-17 | Split `wispwall-core` out of the Tauri crate | Core logic must be testable without a desktop toolchain (and on this machine, which has no MSVC) |
| 2026-12-17 | Reference originals in place; never copy | User files must be untouched |
| 2026-12-18 | `windows-sys` for raw Win32, `windows` crate for COM-heavy APIs (Media Foundation, IDesktopWallpaper) | Raw C-shaped FFI is easiest to verify blind; COM vtable wrappers benefit from generated method bindings |
| 2026-12-18 | Playlist rotation runs in the app (30 s check thread), not the host | Needs settings + library + apply logic; keeps the host single-wallpaper and disposable |
| 2026-12-18 | Tray implemented with Tauri's built-in `tray-icon` feature; icon embedded from PNG | No extra plugin or runtime icon dependency |
| 2026-12-18 | Per-monitor static wallpapers through shell `IDesktopWallpaper` COM | The only OS interface that addresses individual monitors |
| 2026-12-18 | Live wallpapers are limited to one shared wallpaper across monitors | Multiple host processes per monitor multiply state and failure modes; static images already differ per monitor |
| 2026-12-18 | `wispwall-host.exe` ships as a Tauri sidecar (`externalBin`) | The installer must always place both executables together |
