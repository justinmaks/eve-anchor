# Compliance

Anchor **switches and arranges EVE Online client windows. Nothing else.**

This file is the hard line for every feature and pull request. It is copied
from sections 1 and 1.1 of the Anchor plan (v0.5). It is not legal advice and
CCP is the only authority on its own rules: CCP bans behaviors, not programs,
and all third-party tools are used at your own risk.

## 1. What the EULA actually allows

Sources reviewed: the EULA sections CCP quotes in its client modification dev
blog (6.A.2, 6.A.3, 9.C), the 2014/2015 input broadcasting policy, and the
Security team's post on overlays.

| Area | Status | Basis |
|---|---|---|
| Running multiple accounts at once | Allowed | CCP: multiboxing by itself is not a EULA violation (trial accounts excepted) |
| Window switching, thumbnails of whole clients, window layout | Allowed in practice | What EVE-O Preview has done for a decade; works only at the Windows level |
| One action reaching multiple clients (broadcasting / multiplexing) | Banned | 2015 policy: treated like input automation when it has in-game consequences |
| Broadcasting with no in-game effect (e.g. client settings) | Allowed | Explicit exception in the 2015 policy |
| Macros, stored keystrokes, automation | Banned | EULA 6.A.3 |
| Modifying the client or how the game plays (injection, memory, file patching) | Banned, permanent | EULA 6.A.2; client modification is a permanent ban |
| Packet sniffing, reverse engineering | Banned | EULA 9.C |
| Overlays that show elements of another EVE client (its overview, Local, modules) | Banned | Security team: overlays using elements of other clients are against the rules |
| Comfort overlays (voice, chat, Steam) | Tolerated | Same Security post |
| Official ESI API, reading your own log files, copying client settings files | Allowed | Developer license / standard community tooling |

## 1.1 Hard rules for this tool

| # | Rule | Enforced by |
|---|---|---|
| R1 | One input, one client. Never send keyboard or mouse input to EVE windows | CI deny-list on SendInput/PostMessage input messages outside test code |
| R2 | No automation, macros or timed actions against clients | No such feature exists; COMPLIANCE.md |
| R3 | Thumbnails always show the whole client, never a cropped region | DWM source rect fixed to the full client; not user configurable |
| R4 | No touching the client process, its memory, files or network traffic | Only public Win32 window and DWM APIs |
| R5 | Info from other clients is shown outside EVE, never drawn into a client | Thumbnails live in their own windows |

## How the rules are enforced in this repo

- `clippy.toml` `disallowed-methods` makes the input, hook and process-memory
  APIs a compile-time lint error (`disallowed_methods = "deny"` in the
  workspace lints).
- `scripts/compliance-check.ps1` text-scans every crate for the same APIs, the
  DWM source-rect flag, and any attempt to silence the clippy lint. It runs in
  CI and has no allow-list.
- `crates/win` exposes no way to set a DWM source rectangle: the thumbnail
  wrapper always shows the full client area (R3).
- Thumbnails are separate top-level windows owned by Anchor (R5). Anchor never
  changes an EVE window's styles or z-order flags.
- What Anchor does to an EVE window, in full: read its title and owning
  process image name, read its position and size, show it in DWM
  thumbnails, bring it to the foreground (restoring it if minimized), and
  move/resize it to a position the user saved (client layouts and the main
  slot, always the user's own action or setting), minimize it (menu, or the
  opt-in "minimize the other clients" when you switch), and set the Windows
  mixer volume of its audio sessions.
- Background audio (F20) uses the Windows audio session API, the same
  per-app volume as the Windows Volume Mixer. Windows reports which process
  owns each session; Anchor never opens the client process for it, sends it
  nothing, and touches no client file. Every switch is still one window
  coming to the front: audio follows the client you picked, nothing more.
- The EVE settings-copy tool (plan F21) is not part of Anchor: Anchor writes
  nothing into EVE's folders.
- Zoom on hover (M2) is a second DWM thumbnail of the whole client in its
  own click-through, non-activating window: R3 and R5 hold for it as for
  thumbnails.
- The Settings window is a standard Windows dialog owned by Anchor. Because
  the deny-list bans `SendMessage`/`PostMessage` outright (no allow-list,
  even for Anchor's own windows), it uses only the dialog helper functions
  (`SetDlgItemTextW`, `CheckDlgButton`, ...) on its own controls. Profile
  switches and saved layouts move windows and change hotkeys; they never
  send anything to a client.
- No feature flag, config option or build setting relaxes any rule. The only
  test-only build feature (`fake-eve`) widens client *detection* so CI can run
  against the fake client; it never changes what Anchor does to a window.

## Pull request checklist

Every PR answers, in the template: **Does this send input to EVE or show part
of another client?** If yes, it is out of scope.
