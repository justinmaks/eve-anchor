# Configuration

Anchor keeps two files in its settings folder:

| File | Who writes it | What |
|---|---|---|
| `anchor.toml` | **You.** Anchor creates it once, with comments, and never rewrites it. | All settings. |
| `layout.toml` | Anchor, when you move or resize a thumbnail. | Thumbnail positions per character. |
| `logs\anchor.log` | Anchor. | Local log, rotated at 5 MB. |

Keeping your settings and Anchor's own state in separate files means Anchor
can never overwrite your edits or your comments. Both files are written
atomically (temporary file, then rename), so a crash or power cut cannot
leave a half-written file.

## Where the folder is

1. `--config-dir <DIR>` if given.
2. Portable mode: the folder of `anchor.exe`, if it contains an `anchor.toml`.
3. Otherwise `%APPDATA%\Anchor`.

## Reloading

Anchor watches the folder and reloads `anchor.toml` about 0.3 s after you
save it (no polling). If the new file has any error, **nothing** from it is
applied: Anchor keeps the previous settings, shows a notification with the
first error, and writes all errors to the log with their setting path, e.g.

```
general.hide_activ_thumb: unknown setting (typo?)
groups[0].next: Ctrl+Alt+1 is already used by characters[0].hotkey
```

Unknown keys are errors on purpose: a misspelt setting should not be
silently ignored. Tray menu → Reload settings forces a reload.

## Settings reference

```toml
schema_version = 1

[general]
restore_minimized = true           # switching to a minimized client restores it
hide_active_thumb = false          # hide the thumbnail of the client you are playing
hide_when_eve_not_focused = false  # hide all thumbnails while EVE is not in front

[thumbnails]
default_size = [384, 216]          # new thumbnails, at 100% display scale
snap_grid = 8                      # 0 = off
snap_distance = 12                 # snap to other thumbnails' edges; 0 = off
border_active = { color = "#3FA9F5", width = 3 }
border_inactive = { color = "#303030", width = 3 }
label = { font = "Segoe UI", size = 10, color = "#FFFFFF", anchor = "top-left" }

[[characters]]                     # repeat per character
name = "Main Pilot"
hotkey = "Ctrl+Alt+1"
client_rect = { monitor = '\\.\DISPLAY1', x = 0, y = 0, w = 2560, h = 1440 }  # optional

[[groups]]                         # repeat per group
name = "PvP"
next = "Ctrl+Alt+F1"
prev = "Ctrl+Alt+F2"
members = ["Main Pilot", "Tackle Alt"]   # empty = every logged-in client
```

Notes:

- **Hotkeys**: `Ctrl`, `Alt`, `Shift`, `Win` plus a key. Letters, digits and
  other typing keys need at least one modifier, so a hotkey can never eat
  normal typing; `F1`–`F24`, `Pause` and `Insert` may be used alone. If
  another program already owns a hotkey, Anchor says so and carries on
  without it.
- Each hotkey triggers **one** window switch, exactly like clicking a
  taskbar button. Anchor never sends keys or clicks to a client.
- `hide_when_eve_not_focused`: Anchor's own menus count as "EVE in front",
  so thumbnails don't vanish while you use them.
- `client_rect` is applied when Anchor restores that character's client
  from minimized. Monitor names are Windows device names; if the monitor is
  missing, the primary monitor is used (and nothing is saved over your
  setting).
- Character names match case-insensitively.

## layout.toml

```toml
schema_version = 1

[thumbs.Main Pilot]
monitor = '\\.\DISPLAY1'
x = 1200     # relative to that monitor's top-left corner, physical pixels
y = 40
w = 384
h = 216
```

You can delete this file to reset all thumbnail positions. If it is
unreadable, Anchor renames it to `layout.toml.broken` and starts fresh
rather than losing it.
