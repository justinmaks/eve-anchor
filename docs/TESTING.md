# Testing

## Automated (CI, every push)

- Unit tests: title parsing, cycles, hotkeys, placement and snapping
  (`core`); settings, layout, migration and the settings-window writer
  (`config`); settings-window helpers (`app`).
- End-to-end against `fake-eve.exe`: detection, renames, saved thumbnail
  placement, settings hot-reload, clients closing
  (`crates/app/tests/fake_eve_e2e.rs`).
- Performance gates with eight fake clients on an optimised build: idle
  CPU and working set; startup time is printed but not gated, since it
  varies with load on shared CI machines (`crates/app/tests/perf_gates.rs`).
- Compliance deny-list, clippy with and without test features, and a check
  that release builds ignore fake clients.

## Manual compatibility matrix (before each release)

Plan section 7. Tick each cell with real EVE clients and note the Anchor
version and date. Nothing here can be automated: it needs real clients,
real monitors and a human at the keyboard.

| Setup | Win10 22H2 | Win11 24H2+ |
|---|---|---|
| Single monitor, 2 clients | | |
| Single monitor, 4+ clients | | |
| Dual monitor, same DPI | | |
| Dual monitor, mixed DPI (e.g. 100% + 150%) | | |
| Monitor unplugged / plugged in while running | | |
| 10 clients | | |

For each cell, check:

1. Every client gets a thumbnail; logout and character swap update the
   label.
2. Click and hotkey switching: every switch in the log says
   `confirmed direct` (or `via fallback`), never `NOT confirmed` or
   `FAILED`, with clients logged in.
3. Cycle groups step in order and skip logged-out characters.
4. Thumbnails can be dragged, resized and snapped; positions survive a
   restart and a display change.
5. Profiles: switching changes hotkeys, thumbnail and window positions.
6. Saved window positions, main slot and minimize-inactive behave as set.
7. Background audio: only the active client is heard; after Exit, every
   client is back to full volume in the Windows Volume Mixer.
8. Settings window: Save applies at once and keeps comments in
   `anchor.toml`; an invalid value is refused with a clear message.
9. Idle: Task Manager shows Anchor near 0% CPU and under 25 MB memory.

| Anchor version | Date | Tester | Cells covered | Notes |
|---|---|---|---|---|
| | | | | |
