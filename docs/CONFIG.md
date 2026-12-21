# Configuration

Anchor keeps two files in its settings folder:

| File | Who writes it | What |
|---|---|---|
| `anchor.toml` | **You**, in a text editor or the Settings window. Anchor creates it once, with comments. | All settings. |
| `layout.toml` | Anchor, when you move a thumbnail, save window positions or switch profile. | Thumbnail and client window positions per profile and character; the active profile. |
| `logs\anchor.log` | Anchor. | Local log, rotated at 5 MB. |

Keeping your settings and Anchor's own state in separate files means moving
a thumbnail never touches your settings file. Both files are written
atomically (temporary file, then rename), so a crash or power cut cannot
leave a half-written file.

## The Settings window

Tray menu → **Settings...** (or `anchor.exe --settings`) opens a window with
pages for General, Thumbnails, Characters, Cycle groups and Profiles.

- **Save** checks everything with the same rules as the file. If something
  is wrong, nothing is written: the window jumps to the page and row with
  the problem and says what to fix.
- Saving edits `anchor.toml` in place: your comments, the order of settings
  and anything the window does not show (such as `client_rect`) are kept. If
  you edited the file in a text editor while the window was open, those
  edits are kept too, except for values the window also shows.
- **Close** discards unsaved changes.
- Hotkeys taken by another program are listed in the window after saving.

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
restore_layout_on_login = false    # move clients to their saved window positions on login

[thumbnails]
default_size = [384, 216]          # new thumbnails, at 100% display scale
snap_grid = 8                      # 0 = off
snap_distance = 12                 # snap to other thumbnails' edges; 0 = off
zoom_on_hover = 0                  # larger preview while hovering, 1.25 to 4; 0 = off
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

[[profiles]]                       # optional; "Default" always exists
name = "Mining"
hotkey = "Ctrl+Alt+F12"            # optional; press again to go back to Default
groups = ["Miners"]                # cycle groups active in this profile; empty = all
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
- **Window positions** (client layouts): tray menu → *Save all window
  positions* remembers where every logged-in client window is, for the
  active profile; a thumbnail's right-click menu does the same for one
  client. *Move windows to saved positions* puts them back. With
  `restore_layout_on_login`, a client is moved when that character logs in.
  A minimized client is moved when you next switch to it.
- `client_rect` in `anchor.toml` fixes a character's window position and
  wins over saved positions. Otherwise the active profile's saved position
  is used, then the Default profile's. Monitor names are Windows device
  names; if the monitor is missing, the primary monitor is used (and
  nothing is saved over your setting).
- **Profiles**: switching (tray menu or hotkey) changes which cycle groups'
  hotkeys are active, moves thumbnails to that profile's positions (falling
  back to the Default positions), and moves client windows to that
  profile's saved positions, if it has any. Character hotkeys and profile
  hotkeys work in every profile. The active profile is remembered.
- **Zoom on hover**: rest the mouse on a thumbnail to see a larger live
  preview of the *whole* client next to it. It is another DWM thumbnail in
  its own window: it ignores the mouse and never takes focus.
- Character names match case-insensitively.

## layout.toml

```toml
schema_version = 2
active_profile = "Mining"    # absent = Default

[thumbs.Main Pilot]          # Default profile: thumbnail position
monitor = '\\.\DISPLAY1'
x = 1200     # relative to that monitor's top-left corner, physical pixels
y = 40
w = 384
h = 216

[clients.Main Pilot]         # Default profile: client window position
monitor = '\\.\DISPLAY1'
x = 0
y = 0
w = 2560
h = 1440

[profiles.Mining.thumbs.Main Pilot]    # the same, per profile
monitor = '\\.\DISPLAY2'
x = 0
y = 0
w = 320
h = 180
```

Version 1 files (M1) are read as the Default profile. You can delete this
file to reset all saved positions. If it is
unreadable, Anchor renames it to `layout.toml.broken` and starts fresh
rather than losing it.
