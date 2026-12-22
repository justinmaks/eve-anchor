# Anchor

A multibox client manager for EVE Online on Windows. **Anchor switches and
arranges client windows. Nothing else.** It never sends input to a game
client, never reads client memory, and never draws one client into another.
See [docs/COMPLIANCE.md](docs/COMPLIANCE.md).

Status: **alpha**, for testers. Builds are not code-signed yet. See
[CHANGELOG.md](CHANGELOG.md) for what each version contains.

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

## Installing

Needs 64-bit Windows 10 (21H2 or later) or Windows 11. There is no
installer, and Anchor does not need administrator rights.

1. Download `anchor.exe` and `SHA256SUMS.txt` from the
   [Releases page](https://github.com/justinmaks/eve-anchor/releases) (if it
   is empty, no version has been released yet). Do not use copies from
   anywhere else.
2. Check the download. In PowerShell, in the download folder, this must
   print the same value as `SHA256SUMS.txt`:

   ```powershell
   (Get-FileHash .\anchor.exe -Algorithm SHA256).Hash.ToLower()
   ```

   With the [GitHub CLI](https://cli.github.com) you can also verify that
   the file was built by this repository's release workflow:

   ```powershell
   gh attestation verify anchor.exe -R justinmaks/eve-anchor
   ```

3. Put `anchor.exe` in a folder of its own and run it.

Because builds are unsigned, SmartScreen may show "Windows protected your
PC". If the checks above passed and you want to go ahead, choose **More
info**, then **Run anyway**. Smart App Control has no such option and may
block Anchor completely; wait for a signed version rather than turning Smart
App Control off.

### First run

1. Start your EVE clients in windowed or fixed-window mode, then Anchor. A
   thumbnail appears for each client, and Anchor's icon is in the
   notification area (it may be behind the `^` arrow).
2. Click a thumbnail to switch to that client. Drag thumbnails where you
   want them.
3. Right-click the tray icon → **Settings...** to add hotkeys and cycle
   groups. None are set to begin with.

**Clients that are not in front are muted by default.** To change that, set
their volume on the General page of the settings; 100 leaves audio alone.

### Updating and removing

To update, exit Anchor from its tray menu and replace `anchor.exe`. Your
settings are kept. To remove it, exit from the tray menu (this also puts
client volumes back to 100%), then delete `anchor.exe` and the
`%APPDATA%\Anchor` folder.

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
