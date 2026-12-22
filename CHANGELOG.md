# Changelog

Versions follow [Semantic Versioning](https://semver.org). Before 1.0,
settings may change between versions; this file says so when they do.

## 0.1.0-alpha.1 (unreleased)

First test version. It is **not code-signed**, so Windows may warn about it
or block it. See "Installing" in the README.

### Switching

- Finds EVE clients and follows logins, logouts and character swaps.
- Live, always-on-top thumbnail of each whole client: click to switch, drag
  to move, drag the right or bottom edge to resize, snap to a grid and to
  other thumbnails. Positions are remembered per character and monitor.
- Hotkeys per character, and cycle groups with next and previous hotkeys.
  Groups without members can skip or include clients at the login screen.
- Optional: zoom on hover, hide the active client's thumbnail, hide all
  thumbnails while EVE is not in front.

### Windows and profiles

- Save client window positions and restore them on demand or at login.
- Optional main slot: the client you switch to moves to one fixed position.
- Optional: minimize the other clients when switching.
- Profiles with their own cycle groups, thumbnail positions, window
  positions and main slot.

### Audio

- Only the client in front has sound by default; the volume of the others
  is configurable. **On by default:** set `background_volume = 100` to have
  Anchor leave audio alone. Clients return to 100% when Anchor exits.

### Settings

- Settings window, or edit `anchor.toml` by hand; changes apply on save and
  mistakes are explained without losing the working settings.

### Known limitations

- EVE in exclusive fullscreen cannot show thumbnails.
- Minimized clients stop rendering, so their thumbnails freeze.
- If Anchor crashes or is killed, background clients keep their lowered
  volume until Anchor runs again or you raise it in the Volume Mixer.
- EVE-O Preview settings cannot be imported.
