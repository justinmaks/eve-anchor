# Architecture (M3)

One process, one UI thread running a Win32 message loop. Everything is event
driven: one `EnumWindows` pass at startup, then out-of-context WinEvent hooks
(create, destroy, show, hide, name change, foreground, minimize). The loop
waits on window messages and on a folder change-notification handle at once
(`MsgWaitForMultipleObjectsEx`), which is how `anchor.toml` hot-reloads
without a thread or polling. No per-frame work; DWM composites the
thumbnails on the GPU.

Crates: `core` (pure logic) and `config` (file formats) have no Win32 and are
unit tested; `win` wraps Win32; `app` wires them together.

```
WinEvent hooks --> App::on_win_event --> ClientRegistry (core) --> ClientEvent
                                                                      |
WM_HOTKEY / click --> next_in_cycle (core) --> focus_window (win)     |
                                                                      v
                          thumbnail windows + DWM thumbnails (win) <--+

Settings window --> Draft --> render (config, edits anchor.toml in place)
                          --> Settings::parse (same validation as the file)
                          --> write_atomic --> App::apply_settings
```

## Rules the code follows

- **unsafe only in `crates/win`**, every block with a `// SAFETY:` comment
  (`clippy::undocumented_unsafe_blocks = deny`). Other crates
  `#![forbid(unsafe_code)]`.
- **Process check before title check.** A window is a client only if its
  process image is `exefile.exe` (queried with
  `PROCESS_QUERY_LIMITED_INFORMATION`, never memory access) *and* its title
  parses as `EVE` / `EVE - Name`.
- **No messages to other windows.** Titles are read with `GetWindowTextW`,
  which for another process's window reads the cached caption and never
  blocks on a hung client.
- **No `SendMessage` at all**, not even to Anchor's own controls (the
  deny-list has no allow-list). So the settings window is a dialog built
  from an in-memory template and uses only the dialog helper functions; it
  has edit boxes, check boxes, radio buttons and push buttons, and no list,
  combo, tab or hotkey controls (those are driven by messages). Lists are
  pages of rows.
- **Thumbnails show the whole client** (R3): the DWM wrapper has no way to set
  a source rectangle. Zoom on hover is a second full-client DWM thumbnail in
  a click-through, non-activating, topmost window.
- **Re-entrancy:** the handler lives in a `RefCell`. A nested window message
  goes to `DefWindowProcW` (or the dialog manager's default), and a nested
  window event is queued and delivered right after. Panics never unwind
  across FFI.
- **Crash safety:** Anchor never changes EVE windows' styles or topmost
  flags. All of its own windows die with its process.
- **What Anchor does to an EVE window, in full:** read its title, process
  name, position and size; show DWM thumbnails of it; make it the foreground
  window (restoring it if minimized); minimize it (menu); move/resize it to
  a position the user saved or configured. Window-management calls on
  client windows are asynchronous (`ShowWindowAsync`,
  `SWP_ASYNCWINDOWPOS`), so a hung client can never freeze Anchor.
- **Switch confirmation:** `SetForegroundWindow` returning success is
  trusted; the switch is logged as confirmed when the foreground event for
  that window arrives (with the real latency), or as not confirmed after
  1 s.
- **Profiles** are app state, not settings: the active profile is stored in
  `layout.toml`. Switching re-registers hotkeys (only the profile's cycle
  groups), re-places thumbnails and applies saved client positions.
- **Background audio** (F20): COM is initialised apartment-threaded on the
  UI thread. On every foreground change (and login, settings change) Anchor
  enumerates the audio sessions of all active playback devices, matches them
  to EVE clients by process id, and sets each session's mixer level; it only
  writes when the level differs. No session-notification callbacks, so no
  COM objects are implemented. On exit every EVE session goes back to 100%.
- **Performance gates** (`crates/app/tests/perf_gates.rs`): idle CPU
  and working set with eight fake clients, in CI. Startup time is printed
  but not gated: on shared CI machines it varies with load.

## Deviations from plan v0.5 (deliberate)

- **Border and label** are painted with GDI in a strip of the thumbnail
  window that the DWM thumbnail does not cover, instead of a second layered
  window. Simpler, one window per client, same result.
- **DPI awareness** (Per-Monitor V2) is set at startup with
  `SetProcessDpiAwarenessContext` instead of the embedded manifest
  (`assets/app.manifest` is kept for later). Embedding needed a build script,
  and Smart App Control blocks freshly built unsigned build-script exes.
  64-bit exes already run asInvoker without a manifest. Without a manifest
  the settings window uses the classic (unthemed) control look.
- **No synthetic Alt fallback** for focus. Main path is
  `SetForegroundWindow`; fallback is `AttachThreadInput`.
- **Windows-subsystem app** (no console window). When started from a
  terminal it attaches to that terminal, so `--list` and the log are
  visible there.
- **Two files, not one**: `anchor.toml` is the user's; positions and the
  active profile go to `layout.toml`. The settings window edits
  `anchor.toml` with `toml_edit`, which keeps comments, key order and the
  formatting of values it does not change.
- **`toml_edit` without serde**, parsed into a small value tree and
  validated by hand. The `serde`/`toml` default build runs a build script,
  which Smart App Control blocks on unsigned dev machines; hand validation
  also gives path-aware messages ("groups[0].next: ...") and rejects
  unknown keys, with a hint when a key is in the wrong section.
- **No "close client" menu item.** Closing a window means sending it a
  message (`WM_CLOSE`), and sending messages to client windows is on the
  deny-list with no exceptions.
- **Tray icon drawn in code** (`CreateIconIndirect`), because embedding an
  `.ico` resource needs a build script (see above).
- **Fake-EVE harness takes timed actions from its command line**, not stdin
  commands: forwarding stdin from a reader thread into the message loop
  would need `PostThreadMessage`, which is on the deny-list.
- **No hotkey-capture control** in the settings window (it needs
  messages); hotkeys are typed as text, e.g. `Ctrl+Alt+1`, and validated on
  Save.
- **EVE-O Preview import (F14)** was dropped from M2.
- **Settings copy tool (F21)** was dropped from M3: it would be the only
  feature writing into EVE's folders, and character IDs cannot be turned
  into names without the network.
- **No switch-latency gate in CI**: measuring it needs a synthesized hotkey
  press, which the deny-list forbids even in tests. Every real switch logs
  its latency instead.

## Known gaps

- Thumbnails do not re-fit when a client is resized until the next repaint
  (no location-change hook, on purpose: it is high-frequency).
- Builds are not code-signed yet, so Smart App Control may block them.
