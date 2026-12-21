# Anchor

A multibox client manager for EVE Online on Windows. **Anchor switches and
arranges client windows. Nothing else.** It never sends input to a game
client, never reads client memory, and never draws one client into another.
See [docs/COMPLIANCE.md](docs/COMPLIANCE.md).

Status: **M3** (plan v0.5, section 9). Not for public use yet: builds are
not code-signed yet.

## What it does

- Finds EVE clients (`exefile.exe` + title `EVE - Name` / `EVE`) and follows
  logins, logouts and character swaps live.
- Shows a live thumbnail of each whole client in a small always-on-top
  window, labelled with the character name, with a border showing the
  active client.
- **Click** a thumbnail to switch to that client (restores it if
  minimized). **Drag** to move it, **drag its right or bottom edge** to
  resize it; it snaps to a grid and to other thumbnails. Positions are
  remembered per character, per monitor.
- **Right-click** a thumbnail: switch, minimize that client, save or
  restore its window position, forget its thumbnail position, settings.
- Per-character hotkeys and cycle groups (next/prev). None are bound until
  you add them.
- **Client layouts**: save where your client windows are and put them back
  later, or automatically when a character logs in.
- **Profiles** (e.g. "PvP", "Mining"): each has its own active cycle groups,
  thumbnail positions and client window positions. Switch from the tray
  menu or a hotkey.
- **Background audio**: only the client you are playing has sound; the
  others are muted, or play at a volume you choose (Windows mixer level).
- Optional **main slot**: the client you switch to moves into one fixed
  "main screen" position. Optional: minimize the other clients on switch.
- Optional: zoom a thumbnail while the mouse rests on it; hide the
  thumbnail of the client you are playing; hide all thumbnails while EVE is
  not in front.
- A **Settings** window, or edit the settings file by hand; both work, and
  saving from the window keeps your comments in the file.
- Runs in the notification area (tray). Its menu lists your clients and
  profiles and has Settings, window positions, the log folder and Exit.
- Logs switches (with how long Windows took), logins and errors to a local
  log file. Nothing is ever sent anywhere.

EVE must run windowed, fixed window or borderless. Exclusive fullscreen
cannot show thumbnails.

## Settings

Tray menu → **Settings...** opens the settings window. Everything is also
in `%APPDATA%\Anchor\anchor.toml`, created on first start with comments
explaining every option. Anchor reloads the file as soon as you save it. If
something is wrong it keeps the previous settings and tells you what to
fix. See [docs/CONFIG.md](docs/CONFIG.md).

Portable use: put an `anchor.toml` next to `anchor.exe` and Anchor keeps
everything in that folder instead.

```powershell
anchor.exe                       # start (tray icon)
anchor.exe --list                # print detected EVE clients
anchor.exe --settings            # start with the settings window open
anchor.exe --config-dir D:\cfg   # use another settings folder
anchor.exe --help
```

## Building

Needs Rust (pinned in `rust-toolchain.toml`) and Visual Studio Build Tools
with the C++ toolchain and Windows SDK.

```powershell
cargo build --release -p anchor
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
.\scripts\compliance-check.ps1
```

### Testing without EVE

```powershell
cargo run -p fake-eve -- 3                  # 3 windows titled "EVE - TestPilotN"
cargo run -p anchor --features fake-eve     # test build that accepts fake-eve.exe
```

Click a fake-EVE window to step it through a character swap
(`EVE - TestPilotN` → `EVE` → `EVE - SwapPilotN`). The automated
end-to-end test runs both programs:

```powershell
cargo build -p fake-eve
cargo test -p anchor --features fake-eve --test fake_eve_e2e
```

The `fake-eve` feature is for tests only; release builds never enable it
(CI and the compliance script check this).

Performance gates (idle CPU and memory with eight fake clients; startup
time is printed, not gated) run in CI on an optimised build:

```powershell
cargo build --release -p fake-eve
cargo test --release -p anchor --features fake-eve --test perf_gates -- --nocapture
```

The manual release checklist is in [docs/TESTING.md](docs/TESTING.md).

### Smart App Control

On a PC with Windows Smart App Control on, freshly compiled unsigned
executables (including your own builds and test binaries) can be blocked
with "An Application Control policy has blocked this file". Rebuilding
(which produces a new file) usually passes; the real fix for users is code
signing (planned).

## Layout

| Path | What |
|---|---|
| `crates/core` | Pure logic, no Win32: title parsing, cycles, hotkeys, registry, placement and snapping. Unit tested. |
| `crates/config` | `anchor.toml` and `layout.toml`: strict validation, atomic writes. Unit tested. |
| `crates/win` | The only crate with `unsafe`: thin safe Win32/DWM/dialog wrappers. |
| `crates/app` | The `anchor` binary: wiring, thumbnails, switching, profiles, tray, settings window. |
| `crates/fake-eve` | Test harness that imitates EVE client windows. |
| `docs/` | COMPLIANCE.md, ARCHITECTURE.md, CONFIG.md, TESTING.md |

## License

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
