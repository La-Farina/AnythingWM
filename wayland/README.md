# wanythingWM — AnythingWM on Wayland

This is the native Wayland backend of AnythingWM, designed to keep AnythingWM 0.2.3's four modes, three Dynamic layouts, canvas interactions, nine workspaces, and key bindings. The two backends share one Cargo package and layout engine.

The layout engine, bindings, client management, geometry, camera, workspaces and launcher policy are Rust. A small native adapter provides wlroots 0.18.x's compositor, renderer, input and scene graph APIs. There are no Cargo dependencies. AnythingWM uses a single event-loop thread for its Rust policy; frame scheduling and damage tracking are handled by wlroots, and the region picker has a temporary nonblocking pipe/timer while open. It is not an X11 window manager running under XWayland.

## Install on Gentoo

Install Rust/Cargo, a C compiler/linker, pkg-config, wayland-scanner and wlroots **0.18** development files. wlroots has an unstable API, so build against this exact slot; newer 0.19 and 0.20 slots cannot be substituted.

For a direct DRM session, enable wlroots' `drm libinput session` USE flags. Enable `x11-backend` additionally to test under your existing i3/X11 session. Gentoo's official package tree provides the 0.18 slot and wmenu (including arm64 builds).

```sh
# Install native libraries and the lightweight default launcher.
# Run the following via your usual root/Portage workflow.
emerge --ask gui-libs/wlroots:0.18 dev-libs/wayland-protocols gui-apps/wmenu gui-apps/swaybg
```

Then, as your **normal user**:

```sh
cd ~/Downloads/AnythingWM
bash install.sh wayland
wanythingwm --version
```

The installer tests and installs the selected backend. It creates a new `~/.config/anythingwm/wayland.conf` only if it does not exist. It does not modify the X11 config or `~/.xinitrc`.

### Try without leaving i3

From a terminal within your current X11 session:

```sh
wanythingwm --nested-x11
```

The wlroots build must have its X11 backend enabled. In a running Wayland session, try `wanythingwm --nested-wayland`. Use the nested compositor's window for input; the parent window manager may intercept Super shortcuts. If the parent does, temporarily use Alt as the modifier or test from a text TTY. `bash wayland/preview.sh` chooses the appropriate nested backend. On systems where the nested hardware renderer is unavailable, try `WLR_RENDERER=pixman wanythingwm --nested-x11` (if the backend supports shared-memory rendering).

### Start a real Wayland session

Save your work, leave your existing X11 session or switch to a logged-in text TTY. You need GPU KMS/DRM support, a valid `XDG_RUNTIME_DIR` owned by your user, and a seat/session manager giving your user access to the graphics and input devices (e.g. elogind/systemd-logind or seatd, depending on your Gentoo setup).

```sh
unset DISPLAY WAYLAND_DISPLAY
dbus-run-session -- wanythingwm
```

If you do not have D-Bus available, run `wanythingwm` directly. Do not run the compositor as root or put it in `startx`. AnythingWM creates its own Wayland display socket and makes launched applications use that session. Super+Shift+Escape exits; exit before switching TTYs, since this release does not implement native VT switching.

## Features and controls

The default configuration uses Super (Mod4). All bindings are customizable.

| Super + | Display / layout |
|---|---|
| 1 | Canva: infinite logical canvas |
| 2 | Float: desktop-style overlapping windows |
| 3 | Dynamic: nine independent workspaces |
| 4 | Mono: full-screen stacked windows |
| Space | Cycle through display modes |
| N | Dynamic horizontal Niri-inspired scrolling columns |
| Y | Dynamic Hyprland-inspired recursive split |
| D | Dynamic dwm-inspired master and stack |

| Input | Action |
|---|---|
| Super+Return | Native Wayland kitty terminal |
| Super+P | `wmenu-run` application picker |
| Super+Q | Request the focused client close |
| Super+Tab/J | Next window; reveal it in Canva |
| Super+Shift+Tab/K | Previous window |
| Super+Shift+J/K | Swap window order |
| Super+H/L | Shrink/grow layout ratio |
| Super+Arrow keys | Pan Canva |
| Super+Home | Reset canvas origin |
| Super+Left drag | Pan Canva, move a Float window |
| Super+Middle drag | Pan Canva |
| Super+Right drag | Specify region in Canva, resize a Float window |
| Super+Shift+Left/Right drag | Move/resize an individual Canva window |
| Super+Scroll up/down | Zoom Canva around cursor, 10–400% |
| Super+Equal/Minus | Zoom in/out |
| Super+0 | Reset zoom |
| Alt+1…9 | Switch Dynamic workspace |
| Alt+Shift+1…9 | Send focused window to Dynamic workspace |
| Ordinary click | Focus/raise and deliver original click to app |
| Super+Escape | Cancel region/pending placement; Escape also cancels the open native picker |
| Super+Shift+R | Reload config without resetting the current display mode |
| Super+Shift+Escape | Quit cleanly |

### Region launch and zoom

Hold Super, drag right mouse button over the rectangle, then release. AnythingWM outlines the rectangle and opens the Wayland-native menu; select an executable and press Enter. It reserves that rectangle for the next regular newly mapped toplevel within 20 seconds (ignoring parented transients, layer surfaces and popups). Apps that refuse the requested size may not exactly fill the rectangle. The pending placement is cleared on mode switch, cancel or a normal launcher request.

As in the X11 version, zoom updates positions and asks clients to resize to the new geometry rather than scaling cached screenshots. Off-screen Canva surfaces are excluded from the rendered scene. Zoom and pan only change Canva geometry; Float locations and Dynamic workspace state remain separate.

## Configuration

```sh
wanythingwm --defaults
wanythingwm --check
nano ~/.config/anythingwm/wayland.conf
```

Use the same format as AnythingWM: color, gap, border, ratio, camera step, zoom_step, mode, layout, terminal, launcher, region_launcher, and `bind` lines. Override individual settings; leave omitted ones at their defaults. A binding prefixed by `!` is independent of the main modifier.

Wayland-specific settings:

```ini
background = 101318
autostart = swaybg -i "$HOME/Pictures/wallpaper.jpg" -m fill
terminal = kitty -o linux_display_server=wayland
launcher = wmenu-run
region_launcher = "$ANYTHINGWM_BIN" --commands | wmenu
```

The autostart command runs only when the compositor starts. Use a native wallpaper utility such as swaybg rather than feh, which is X11-specific. A different launcher can be configured, for example `launcher = fuzzel` and `region_launcher = "$ANYTHINGWM_BIN" --commands | fuzzel --dmenu`. The region command must print one selected command, or exit nonzero on cancel. For a keyboard layout, set XKB_DEFAULT_LAYOUT (and optionally XKB_DEFAULT_VARIANT/OPTIONS) before starting.

## Architecture and protocol support

- Rust 1.74+, edition 2021; no Cargo registry dependencies.
- wlroots 0.18, native Wayland, XDG shell and layer shell, XDG activation, XDG output, viewporter, seat keyboard/pointer input, primary selection and data-device clipboard, server-side border negotiation, cursor-shape protocol and standard application cursors.
- Output backends selected by wlroots: DRM/libinput, nested Wayland, optional nested X11, or headless Pixman. Outputs share a single logical rectangle, as in the original AnythingWM. There is no independent per-monitor workspace policy.
- Software or GPU rendering is handled by wlroots. The compositor must own real output buffers, so an X11-WM-sized RAM footprint is not a realistic promise. No compositor animations or permanent Rust polling loop.

`../src/layout.rs` ports the original pure geometry algorithms. `src/main.rs` is the window-management policy, and `native/backend.c` is the wlroots glue isolated behind opaque handles. The build uses the C compiler and pkg-config, and generates private protocol headers from the bundled XML using wayland-scanner. Unlike AnythingWM X11, the shared library stack is required at runtime.

## Tests

```sh
cargo test --offline --no-default-features --features wayland
cargo build --release --offline --no-default-features --features wayland
cd wayland
bash tests/build-client.sh
python3 tests/smoke.py
# Optional: verify the installed wmenu and swaybg utilities.
python3 tests/native-tools.py
```

The integration test uses an inherited private socketpair instead of a public listening socket so it works in restricted CI environments. It creates real XDG clients and layer surfaces, sends virtual keyboard/mouse events (only enabled on this explicit test-only connection), checks actual client configure sizes and focus, exercises workspace transfer, tiling layouts, Mono, float resize, Canva zoom, rectangle launch and closing, and checks clean exit. Virtual-input globals are NOT offered by the normal compositor.

The original 0.1.0 prototype passed all 13 Rust unit tests, the real-client integration test, and the optional native wmenu and swaybg tests on the headless backend. The integration process measured 10,548 KiB RSS, 9,750 KiB PSS and zero CPU ticks during a two-second idle sample at 1280×720 (not a native DRM benchmark).

### Current limitations

This is the first native Wayland port. Headless CI uses private socketpairs. On Gentoo ARM64, Foot, Kitty and QuickNotes were reported working; LibreWolf did not open. Early XDG configure warnings have been observed. Neither issue is resolved in this release. Tested on Linux x86_64 using wlroots 0.18.2 and headless Pixman; the source targets Linux on ARM64 and x86_64. It does not implement XWayland, desktop portals, session recovery, screen lock, full drag-and-drop support, per-monitor workspace layouts, touch/tablet input, screen casting or fractional output scale configuration. Native Wayland apps are the target. Wayland clients have final control over buffer sizes; layout requests cannot force a noncooperating client to resize. Use the X11 backend for X11-only applications for now.

License: GPL-3.0-or-later; wlroots tinywl reference notice in `native/tinywl-LICENSE`. Upstream protocol XML files retain their own embedded permissive license notices.
