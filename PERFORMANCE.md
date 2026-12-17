# Wispwall Performance Validation

Wispwall's promise is "maximum functionality, minimum resource consumption".
Performance claims must come from repeatable measurements on real Windows
hardware, never from estimates or CI virtual machines.

## What to measure

For each scenario record: CPU usage, process memory (working set and private
bytes), GPU engine activity, and observed frame rate.

Scenarios (from the product spec):

1. Live wallpaper at the default 30 FPS, desktop visible.
2. Live wallpaper at 15 FPS.
3. Live wallpaper at 60 FPS.
4. A maximized foreground application covers the wallpaper.
5. A fullscreen application (game/video) is running.
6. Battery Saver mode with static fallback enabled.
7. Idle desktop for at least five minutes.
8. Repeated apply/remove cycles: check for leaked processes or growing memory.

## Procedure

- Use Windows Task Manager (Details/Performance) and Performance Monitor
  (GPU Engine counters).
- Record Windows version, CPU, GPU, display resolution/scaling, power mode,
  Wispwall version and test duration.
- Warm up briefly, then repeat each scenario three times; compare medians and
  keep the raw observations.
- Test on physical hardware. GitHub-hosted runners are valid for build and
  correctness checks, not for GPU or idle-power benchmarks.

## Targets (to be validated, not yet claimed)

- Static wallpaper: no Wispwall process needs to keep running after apply
  (the shell draws it) – measured idle cost should be zero.
- Live wallpaper: no busy-wait; render loop paced by a waitable timer.
- Rendering pauses when covered by fullscreen apps or in saver modes.
- Settings UI and image decoding never run on the render thread.

## Published numbers

None yet. Add a dated table here only after running the procedure above on
identified hardware.
