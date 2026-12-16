# AnythingWM 0.4.1 — X11 and Wayland

**wanythingWM** brings native Wayland support to AnythingWM alongside **xanythingWM** for X11.
Both share Canva, Float, Dynamic and Mono, including canvas zoom, drag-to-launch regions,
three tiling layouts and nine Dynamic workspaces. Install either backend or both from one Rust package.
Both use the Linux task name `anythingWM`. The command line distinguishes them.

| Backend | Launch | Configuration |
| --- | --- | --- |
| X11 | `xanythingwm` | `~/.config/anythingwm/config` |
| Wayland | `LIBSEAT_BACKEND=seatd dbus-run-session -- wanythingwm` | `~/.config/anythingwm/wayland.conf` |

Run `bash install.sh` for both, or `bash install.sh x11` / `bash install.sh wayland` for just one.
Use X11 from startx and Wayland directly from a logged-in TTY with seat access.
See [Wayland setup, controls and tests](wayland/README.md). On Gentoo enable the
`wayland` USE flag for Kitty and ensure the seat manager is running.
The default Cargo feature is X11. Build both with `cargo build --release --all-features`.
The two binaries have independent native library requirements.

## 0.4.1 — Wayland memory

- Default desktop pointer: one built-in 16×24 image. Application cursor surfaces still work. Other named shapes load the theme on demand and keep it for reuse. Set XCURSOR_THEME=Adwaita (or your preferred installed theme) before launch for themed arrows from startup; this uses more memory.
- Physical keyboards share the compiled keymap but retain independent modifier state. Virtual keyboards supply their own maps. On glibc a one-shot timer returns free heap pages after startup, keyboard setup and window closures.
- Run `bash wayland/memory.sh` from the source directory with wanythingwm running. RSS counts all resident mappings, PSS apportions shared pages, and Pss_Anon is just the anonymous subset. These numbers exclude separate client processes and may exclude graphics allocations. For comparisons use the same output, renderer, apps and cursor theme. Wait a second after closing windows. The headless benchmark is not an Asahi DRM measurement.

## New in 0.4.0

- In Dynamic mode (Super+3), hold Super, press the left button anywhere on a tiled window, drag to another tile and release. The destination is outlined. The windows trade slots, not application contents. The grabbed window stays focused. A gap or Super+Escape cancels the drop. Swaps stay inside the current workspace. Niri can scroll on refocus. Float and Canva gestures are unchanged.
- Put `canvas_outline = FF8844` in your X11 config or Wayland config, then Super+Shift+R. The color also marks swap destinations. Without it the active border color is used. RGB hex is accepted with or without a leading #.
- For separate Dynamic workspace banks, set `ANYTHINGWM_MONITORS='0,0,1920,1080;1920,0,1920,1080'` before startup. Use nonoverlapping x,y,width,height rectangles in logical pixels for your actual screens. Up to eight fixed rectangles, no automatic hotplug remapping. Omit for one shared desktop. Each has nine workspaces. Click a window or use Super+PageUp/PageDown to select a monitor. Add Shift to send the focused window to the other monitor. Alt+1–9 selects a workspace on the active monitor. Layout style and ratio are global.
- Set `ANYTHINGWM_RESTORE=1` before launch to save mode, layout, ratio, zoom, camera and active workspaces on clean exit or Super+Ctrl+S. Files: `$XDG_STATE_HOME/anythingwm/{x11,wayland}`, defaulting to ~/.local/state. No window contents, credentials or application commands are saved. This is not application or crash recovery.
- Read [Wayland integrations](wayland/README.md#optional-integrations) before enabling capture, XWayland or experimental locking.

## Wayland quick start

Build with wlroots 0.18, wayland-scanner, xkbcommon and a C compiler. Run as your
regular user from a logged-in TTY with seat access and a valid XDG_RUNTIME_DIR:

```sh
bash install.sh wayland
LIBSEAT_BACKEND=seatd dbus-run-session -- wanythingwm
```

Omit the seatd override if you use logind. Super+Enter opens Kitty, Super+P opens
wmenu-run, and Super+Shift+Escape exits. For Foot, set `terminal = foot` in
`~/.config/anythingwm/wayland.conf`. Ctrl+Alt+F1–F12 requests a VT switch in native DRM sessions. XWayland is optional.

On Gentoo ARM64, Foot, Kitty and QuickNotes were reported working. LibreWolf
did not open on that setup; the cause remains unconfirmed. See the
[Wayland guide](wayland/README.md) for dependencies and configuration.

## X11 backend


A keyboard-driven X11 window manager in Rust. One process, a blocking XCB event loop, no third-party Rust crates. No compositor, animation timer, panel or background service. The region launcher uses a nonblocking pipe in the main event loop without a worker thread. Dynamic has nine independent groups of windows. Other modes show all windows.

The WM defines its own default arrow cursor and uses it during Super mouse gestures. Applications retain their own context-specific cursors during normal use. No xsetroot command is needed.

Click-to-focus replays the original mouse event and releases the synchronous pointer grab, so switching focus does not leave mouse input frozen.

## Try inside i3

Build with Rust 1.74+, Cargo, a C linker and libxcb development files. Gentoo users need x11-libs/libxcb (already installed with a typical Xorg desktop). The WM does not link libX11, libXcursor or libm. Preview additionally uses Xephyr (the xephyr USE flag on x11-base/xorg-server), xauth, mcookie, xdpyinfo and optionally xmessage. Check availability with `command -v Xephyr xauth mcookie xdpyinfo xmessage`.

```sh
cargo test --offline
cargo build --release --offline
bash preview.sh
```

The preview opens a private nested X display. Focus it and press Ctrl+Shift together to toggle Xephyr's keyboard and pointer grab if i3 takes your shortcuts. Super+Shift+Escape exits AnythingWM and closes the preview and its clients. Save work before closing. If your terminal needs GPU acceleration unavailable in Xephyr, set terminal = xterm in the config and install xterm.

## Modes

| Super + | Mode | Behavior |
|---|---|---|
| 1 | Canva | Pan and zoom an open plane. Draw a rectangle, select an application, and open it in that rectangle. |
| 2 | Float | Overlap windows, click to focus and raise. Independent geometry from Canva. |
| 3 | Dynamic | Nine workspaces. Reuse the last tiling style. Opening or closing a window reflows only the active workspace. |
| 4 | Mono | Stack every window at full screen without borders. Cycle focus to switch. |
| Space | Cycle | Canva → Float → Dynamic → Mono → Canva |
| N | Niri-inspired | Horizontal scrolling strip. Each window occupies one column. Focus scrolls into view. |
| Y | Hyprland-inspired | Recursively split the remaining rectangle along its longer dimension. |
| D | dwm-inspired | One master on the left, equal-height stack on the right. |

The last three shortcuts enter Dynamic directly. These are layout approximations. The horizontal strip has no grouped columns and recursive splits follow client order.

## Controls

Hold Super with each key or mouse button below. Click an unfocused window normally to raise it.

| Input | Action |
|---|---|
| Return / P | Run kitty / dmenu_run by default |
| J or Tab / K or Shift+Tab | Next / previous window. In Canva this recovers offscreen windows. |
| Shift+J / Shift+K | Reorder the focused window |
| H / L | Adjust column width, first split or master share by 5 percentage points |
| Arrows / Home | Pan Canva / return to origin |
| Left drag (Canva) | Pan the entire canvas, including when dragging over a window |
| Right drag (Canva) | Draw a rectangle, release, then select an application in dmenu |
| Wheel up/down or Equal/Minus (Canva) | Zoom in/out around the pointer (10–400%) |
| 0 (Canva) | Restore 100% zoom around the pointer |
| Shift+Left / Shift+Right drag (Canva) | Move / resize a single window |
| Middle drag (Canva) | Pan the entire canvas |
| Left / right drag (Float) | Move / resize a single window |
| Escape | Cancel a region selection or pending placement |
| Q | Ask client to close via WM_DELETE_WINDOW |
| Shift+R | Reload settings and shortcuts |
| Shift+Escape | Quit and restore floating geometry |

These separate shortcuts work in Dynamic mode only.

| Input | Action |
|---|---|
| Alt+1…9 | Switch workspace |
| Alt+Shift+1…9 | Send focused window to another workspace, keeping you on the current one |

Inactive workspaces are unmapped, so they cannot be clicked or receive focus accidentally. Switching to another mode reveals all windows, and returning to Dynamic restores the previous workspace. Each workspace remembers its last focused client. Newly opened windows belong to the last selected Dynamic workspace. All workspaces use the selected Dynamic layout.

### Canva region launching and zoom

Install dmenu (Gentoo package x11-misc/dmenu) for the default region selector. Draw a rectangle at least 32×32 pixels, then release the mouse. The menu appears just like Super+P. Select or type a command and press Enter. Escape in dmenu cancels without reserving geometry. A successful selection runs the command and places the next newly mapped non-transient managed window in the selected region within 20 seconds. Launches which reuse existing windows cannot receive a new rectangle, and concurrent unrelated window creation can claim the region. Super+Escape clears any pending placement.

Zoom changes the dimensions and locations of actual X11 windows. Client contents can reflow and fonts keep their normal size. The zoom factor and world positions persist across mode switches within the same session.

## Configure

The built-in config works without a file. To edit a copy without overwriting an existing one, run

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/anythingwm"
mkdir -p "$dir"
cp -n config "$dir/config"
target/release/xanythingwm --check
```

Settings override defaults line by line. Use full-line # comments, six-digit RGB colors and X11 keysym names. Ranges are gap 0–100 px, border 0–20 px, ratio 20–90 percent, step 1–10000 px, zoom_step 5–100 percent (each zoom-in multiplies magnification by 1 + zoom_step/100; zoom-out divides by the same factor). Modifier accepts Super or Alt. A binding starting with ! uses the listed modifiers directly, without inheriting the main modifier. If you change the main modifier to Alt, disable or remap overlapping mode/workspace shortcuts. Reload retains the current mode, layout and view. The mode and layout settings control startup. Invalid settings leave the running config in place. Keysyms are resolved during startup and reload. Commands execute through your shell, so only use trusted config files.

```ini
terminal = quickterm
gap = 5
active = #38df92
zoom_step = 25
region_launcher = dmenu_path | dmenu -l 10
bind q = none
bind Shift+q = close
bind b = exec firefox
bind Ctrl+Return = exec kitty -e yazi
```

## Standalone X11 session

```sh
cargo install --offline --path .
```

Use `exec "$HOME/.cargo/bin/xanythingwm"` as the final command of a dedicated startx session script. Keep your current i3 startup file intact while testing. A second manager on the same display will be refused.

## Verification and limits

v0.2.3 switches the protocol backend to XCB, uses the server's core arrow cursor and removes the launcher worker and libm dependency. The default configuration, all modes and shortcuts remain unchanged. The X11 keysym name table is bundled (upstream notices in src/keysyms.NOTICE).

To measure on Linux, run `grep -E "^(Rss|Pss|Private_Dirty):" /proc/$(pgrep -n -x anythingWM)/smaps_rollup` from another terminal. RSS includes the full resident shared-library pages; PSS apportions those pages among processes. The 1–1.5 MiB RSS goal is hardware/libc/build dependent. Measure after normal use as well as at startup; client applications and the X server are separate processes.

To reproduce the click-to-focus regression test, run `xvfb-run -a -s '-screen 0 1200x800x24 -nolisten tcp' python3 tests/focus-click.py "$(realpath target/release/xanythingwm)"`. This requires Python 3, libXtst and xdotool for testing only. It checks that clients actually receive button press/release events after focus changes in all layouts.

Run `bash tests/smoke.sh` after the release build with xvfb-run, Xvfb, xauth, xmessage, xdotool and xwininfo installed. It exercises startup adoption, exclusive WM ownership, geometry, dragging, panning, workspace switching and sending, focus, reload, close and shutdown. If dmenu is available, it also tests actual region selection, cancellation and zoom. It samples Linux memory and idle CPU where available. A deliberately invalid reload prints a gap error.

X11 uses one logical screen unless monitor rectangles are provided. No dock reservations, title bars or complete EWMH/ICCCM support. Dialogs tile like other windows. Very deep recursive splits can shrink to single pixels. Canva uses 64-bit world coordinates and parks distant windows offscreen within X11 limits. Canva windows remain mapped, so client applications may keep rendering. The default bindings assume Mod4 for Super and Mod2 for Num Lock.

## License

AnythingWM is licensed under the GNU General Public License, version 3 or (at your option) any later version (GPL-3.0-or-later). See the LICENSE file.
