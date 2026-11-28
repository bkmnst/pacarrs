# Application icon

`icon-16.png` is the maze player sprite, cut pixel for pixel from a native
frame of the game (13x16, centred on a transparent 16x16 canvas). Unlike the
rest of the repository, it is ROM-derived data, committed on purpose at the
owner's request.

Regenerate the other sizes, `pacman-arrangement.ico` and
`pacman-arrangement.icns` after changing the source:

```sh
tools/dev/make-icons.py crates/pacman-arrangement/assets/icon
```

How each platform picks it up:

- **All platforms, running window:** `src/frontend/mod.rs` passes `icon-64.png`
  to the window (title bar, taskbar, Alt-Tab on Windows and X11).
- **Windows executable:** `build.rs` embeds `pacman-arrangement.ico`, so
  Explorer and shortcuts show it. Needs the Windows SDK resource compiler
  (`rc.exe`, part of the Visual Studio C++ build tools); without it the build
  warns and only the window icon is set.
- **macOS:** the Dock icon comes from an app bundle. `cargo install
  cargo-bundle && cargo bundle --release -p pacman-arrangement` builds
  `Pac-Man Arrangement.app` from `[package.metadata.bundle]`;
  `pacman-arrangement.icns` is also available for bundling by hand.
- **Linux:** the window sets app id / `WM_CLASS` `pacman-arrangement`.
  Wayland shows icons only through a `.desktop` file with that name:

  ```sh
  for s in 16 32 48 64 128 256 512; do
    install -Dm644 icon-$s.png ~/.local/share/icons/hicolor/${s}x${s}/apps/pacman-arrangement.png
  done
  install -Dm644 ../linux/pacman-arrangement.desktop ~/.local/share/applications/pacman-arrangement.desktop
  ```

  (`icon-16.png` is the source; the loop expects it under that name too.)
