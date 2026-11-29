# Changelog

## [0.2.0] - 2026-11-29

- Make SDL3 the default frontend with a ROM-font pause menu, live settings,
  validated arcade DIP controls and immediate replacement toasts.
- Resolve keyboard and gamepad controls through configurable P1/P2 bindings;
  Q remains available to player two.
- Add native 7:9 and optional arcade 3:4 presentation, proportional
  INTEGER/SMOOTH overlays, and an optional GPU CRT module.
- Add optional corrected ghost names, intro skipping, controller rumble and
  direct PRACTICE stage selection with protected persistent high scores.
  Windowed defaults enable free play and corrected names; Run-Ahead is optional
  and defaults to off;
  headless/oracle gameplay remains original.
- Wait for pending GPU presentation work before reading input, using a
  one-frame GPU queue independently of the CRT feature.
- Hold complete frames during reset, stage initialization and skipped
  instructions, including speculative presentation.
- Correct mirror-ghost collision ownership and boss-practice palette startup.
- Fix CRT HLSL compilation with the Windows shader compiler.
- Reconstruct missing freeze-item, ghost-turn and frozen-eaten-ghost handlers
  and their continuations found in player crash reports.
- Package first-launch ROM setup, portable settings and automatic crash
  reports on Windows, Linux and macOS.

## [0.1.0] - 2026-11-28

- Extract Pac-Man Arrangement and all runtime and verification dependencies
  from ncv2rs into a standalone workspace with a fresh Git history.
- Retain both desktop frontends, native sound, EEPROM persistence, replay
  recording, differential tests and cross-platform release packaging.
- Remove the original-mode Pac-Man preview and collection-wide planning.
