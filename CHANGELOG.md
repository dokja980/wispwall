# Changelog

All notable changes to Wispwall. Versions follow the project phases.

## [0.5.0] - 2026-12-18

First complete feature set (Phases 1–5 of the product specification).

### Added

- **Wallpaper library** backed by SQLite: import single files, multiple files,
  whole folders or drag-and-drop; content-hash duplicate detection; cached
  thumbnails; search, filters, sorting and favorites. Original files are never
  moved or modified.
- **Static wallpapers** applied through the native Windows mechanism, so nothing
  keeps running after the change.
- **Live wallpapers**: a separate native host process renders GIF and video
  wallpapers behind the desktop icons (no WebView involved). Media Foundation
  decoding with GPU video processing where available.
- **Smart performance**: fullscreen-app detection, Battery Saver / Balanced /
  Performance modes, adaptive FPS under system or host load, battery awareness,
  and automatic static fallback with a cached still frame.
- **Collections and playlists**: group wallpapers and rotate them automatically
  (sequential or random, 30 minutes to custom intervals).
- **Profiles**: quick-switch presets (Gaming, Study, Normal, Custom) for
  performance behavior.
- **Multi-monitor**: per-monitor static wallpapers through the shell's
  `IDesktopWallpaper`; live wallpapers render on every monitor.
- **System tray**: show, pause, resume and quit without the main window, plus
  close-to-tray behavior.
- **Windows startup integration** (per-user, no admin rights).
- **Performance dashboard** with live host statistics.
- **Packaging**: NSIS installer and a portable zip, produced by CI.

### Known limitations

- Audio for video wallpapers is not rendered yet.
- Different live wallpapers per monitor are not supported (static images can
  differ per monitor).
- Runtime behavior is verified by automated tests and Windows CI builds;
  on-hardware verification is tracked in `docs/TESTING.md`.
