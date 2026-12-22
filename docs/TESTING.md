# Wispwall Test Matrix

Automated checks (every push): unit tests for `wispwall-core` and
`wispwall-host`, Clippy for the whole workspace, and a Windows build of the app,
the host and the installer.

The table below is for **manual verification on Windows hardware**. Nothing here
is claimed as tested until a run is recorded.

| # | Scenario | Steps | Expectation | Status |
|---|---|---|---|---|
| 1 | Install | Run the NSIS installer from the CI artifact | Installs per-user, no admin prompt, both exes present | Not run |
| 2 | Static wallpaper | Import an image, Apply | Desktop changes; closing Wispwall leaves the wallpaper | Not run |
| 3 | GIF wallpaper | Import a GIF, Apply | Animates behind icons; pause/resume/stop work | Not run |
| 4 | Video wallpaper | Import an MP4, Apply | Plays and loops; CPU stays low with hardware decode | Not run |
| 5 | Fullscreen pause | Play a game / fullscreen video | Playback pauses; resumes when it closes | Not run |
| 6 | Battery Saver | Enable mode, unplug | Live wallpaper swaps to a still frame; restores on AC | Not run |
| 7 | Adaptive FPS | Load the machine heavily | FPS cap drops; recovers when the load ends | Not run |
| 8 | Playlists | Add 2+ wallpapers, Start rotation with a 30 min interval | Wallpaper switches without repeats in random mode | Not run |
| 9 | Profiles | Switch Gaming / Study | Settings change immediately and persist | Not run |
| 10 | Multi-monitor | Two displays, assign different static wallpapers | Each monitor shows its own image | Not run |
| 11 | Tray | Close the window, use tray menu | App hides to tray; pause/resume/quit work | Not run |
| 12 | Startup | Enable "Start with Windows", reboot | Wispwall starts minimized after sign-in | Not run |
| 13 | Uninstall | Uninstall from Settings → Apps | No leftover processes, tray icons or Run-key entry | Not run |
| 14 | Windows 11 24H2+ desktop | On 24H2 or later, Apply a GIF | Animates behind the icons; `host.log` says `desktop layout Progman` | Not run |
| 15 | Windows 10 desktop | On Windows 10, Apply a GIF | Animates behind the icons; `host.log` says `desktop layout WorkerW` | Not run |
| 16 | Scaled display | Set display scaling to 125% or 150%, Apply a GIF | Covers the whole screen, no gaps | Not run |
| 17 | Video colours | Apply an MP4 with obvious red and blue areas | Colours match the file (not red/blue swapped) | Not run |
| 18 | Live then static | Apply a GIF, then Apply a still image | The image replaces the animation | Not run |
| 19 | Restore on launch | Apply a GIF, quit Wispwall, start it again | The GIF resumes without clicking Apply | Not run |
| 20 | Explorer restart | While a GIF plays, restart Explorer in Task Manager | The GIF reappears within a few seconds | Not run |
| 21 | Host failure | Apply a GIF, make the host fail (delete the file) | A red message with the reason appears; no silent success | Not run |

Record results with Windows version, GPU and resolution in `PERFORMANCE.md`
(for resource numbers) or as an issue on GitHub.
