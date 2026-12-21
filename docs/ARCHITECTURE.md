# Architecture (M1)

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
WinEvent hooks â”€â”€> App::on_win_event â”€â”€> ClientRegistry (core) â”€â”€> ClientEvent
                                                             â”‚
WM_HOTKEY / click â”€â”€> next_in_cycle (core) â”€â”€> focus_window (win)
                                                             â”‚
ClientEvent â”€â”€> thumbnail windows + DWM thumbnails (win) <â”€â”€â”€â”˜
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
- **Thumbnails show the whole client** (R3): the DWM wrapper has no way to set
  a source rectangle.
- **Re-entrancy:** the handler lives in a `RefCell`. A nested window message
  goes to `DefWindowProcW`, and a nested window event is queued and delivered
  right after. Panics never unwind across FFI.
- **Crash safety:** Anchor never changes EVE windows' styles or topmost
  flags. All of its own windows die with its process.
- **What Anchor does to an EVE window, in full:** read its title, process
  name and size; show a DWM thumbnail of it; make it the foreground window
  (restoring it if minimized); minimize it (menu); move/resize it to a
  configured `client_rect` when restoring. Window-management calls on
  client windows are asynchronous (`ShowWindowAsync`,
  `SWP_ASYNCWINDOWPOS`), so a hung client can never freeze Anchor.
- **Switch confirmation:** `SetForegroundWindow` returning success is
  trusted; the switch is logged as confirmed when the foreground event for
  that window arrives (with the real latency), or as not confirmed after
  1 s. M0 checked `GetForegroundWindow` immediately, which for a window on
  another thread can still show the old window, so it took the fallback
  path on every switch.

## Deviations from plan v0.5 (deliberate)

- **Border and label** are painted with GDI in a strip of the thumbnail
  window that the DWM thumbnail does not cover, instead of a second layered
  window. Simpler, one window per client, same result. Revisit if labels
  must overlap the preview.
- **DPI awareness** (Per-Monitor V2) is set at startup with
  `SetProcessDpiAwarenessContext` instead of the embedded manifest
  (`assets/app.manifest` is kept for later). Embedding needed a build script,
  and Smart App Control blocks freshly built unsigned build-script exes.
  64-bit exes already run asInvoker without a manifest.
- **No synthetic Alt fallback** for focus. Main path is
  `SetForegroundWindow`; fallback is `AttachThreadInput`. The plan has the Alt
  press off by default anyway, and leaving it out keeps the deny-list free of
  exceptions.
- **Windows-subsystem app** (no console window). When started from a
  terminal it attaches to that terminal, so `--list` and the log are
  visible there.
- **Two files, not one** (M1): `anchor.toml` is the user's and is never
  rewritten; thumbnail positions go to `layout.toml`. Rewriting one file
  would have meant either losing the user's comments or a fragile
  comment-preserving editor. See CONFIG.md.
- **`toml_edit` without serde**, parsed into a small value tree and
  validated by hand. The `serde`/`toml` default build runs a build script,
  which Smart App Control blocks on unsigned dev machines; hand validation
  also gives path-aware messages ("groups[0].next: ...") and rejects
  unknown keys.
- **No "close client" menu item.** Closing a window means sending it a
  message (`WM_CLOSE`), and sending messages to client windows is on the
  deny-list with no exceptions. Use the client's own close button.
- **Tray icon drawn in code** (`CreateIconIndirect`), because embedding an
  `.ico` resource needs a build script (see above).
- **Fake-EVE harness takes timed actions from its command line**, not stdin
  commands: forwarding stdin from a reader thread into the message loop
  would need `PostThreadMessage`, which is on the deny-list.

## Known gaps

- Thumbnails do not re-fit when a client is resized until the next repaint
  (no location-change hook, on purpose: it is high-frequency).
- Settings are edited in `anchor.toml`; the settings window is M2.
- Builds are unsigned (M2), so Smart App Control may block them.
