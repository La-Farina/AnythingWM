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

If you do not have D-Bus available, run `wanythingwm` directly. Do not run the compositor as root or put it in `startx`. AnythingWM creates its own Wayland display socket and makes launched applications use that session. Super+Shift+Escape exits; Ctrl+Alt+F1–F12 now requests VT changes through a native wlroots session, not a nested one. On keyboards with media keys hold Fn too.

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
- Output backends selected by wlroots: DRM/libinput, nested Wayland, optional nested X11, or headless Pixman. Outputs share a single logical rectangle, as in the original AnythingWM. Use ANYTHINGWM_MONITORS for independent Dynamic workspaces; see the main README.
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

Run `python3 tests/capture.py` from wayland/ for the optional grim test.
The protocol tests exercise actual client configure/ack, tiling exchange, early decoration and maximize requests, layer keyboard focus, locking, unlock, application focus restoration and shutdown on headless Pixman.

## Optional integrations

Set environment variables **before** starting wanythingwm. Example:

```sh
ANYTHINGWM_SCALE=1.25 ANYTHINGWM_XWAYLAND=1 LIBSEAT_BACKEND=seatd dbus-run-session -- wanythingwm
```

- **Scale:** ANYTHINGWM_SCALE=0.5 through 4 (one scale for all outputs). Fractional-scale v1 and viewporter support. Use logical sizes in monitor rectangles.
- **XWayland:** ANYTHINGWM_XWAYLAND=1 enables lazy rootless XWayland. Requires wlroots 0.18 built with XWayland support, xcb-ewmh and xcb-icccm headers at compile time, and the Xwayland executable at runtime. The X11 nested backend flag alone is insufficient. Standard X windows are managed; override-redirect popups are not tiled. Not verified with a running XWayland server here. For LibreWolf, fully quit the app and try `GDK_BACKEND=x11 MOZ_ENABLE_WAYLAND=0 librewolf` from a terminal inside this session. Native Wayland LibreWolf startup remains unverified. Log stderr for diagnostics.
- **Capture:** ANYTHINGWM_CAPTURE=1 exposes wlr-screencopy to **every client** of the session, not just the portal. Use only with trusted applications. Off by default. Try `grim screenshot.png` or `wf-recorder -f capture.mkv` with the respective utilities installed. Keep private information off the desktop.
- **Portals:** Install xdg-desktop-portal, its wlr and gtk backends, PipeWire and a session manager. Copy the supplied settings if you do not already have a custom configuration:
  `mkdir -p ~/.config/xdg-desktop-portal && cp -n wayland/anythingwm-portals.conf ~/.config/xdg-desktop-portal/` (from project root). Export ANYTHINGWM_PORTALS=1 and ANYTHINGWM_CAPTURE=1, then start a fresh D-Bus session. This imports WAYLAND_DISPLAY, XDG_CURRENT_DESKTOP and XDG_SESSION_TYPE with dbus-update-activation-environment. Set ANYTHINGWM_SYSTEMD=1 only if using a systemd user manager. Portal selection and streaming depend on those external services, not bundled.
- **Experimental lock:** ANYTHINGWM_LOCK=1 advertises ext-session-lock-v1. Use a compatible external locker such as swaylock. Optional config: `bind Ctrl+l = exec swaylock`. A lock request during a drag may be refused. A locker disconnect without unlock deliberately leaves a black shield; recovery can require ending the session from a different TTY and losing unsaved work. Test only in a disposable session. This is not security-audited; do not rely on it for unattended systems. Leave disabled for untrusted clients.
- **Input:** Touch contacts, tablet-v2 stylus proximity/motion/tip, pressure and tilt, basic mouse fallback, and validated pointer/touch data-device drags with drag icons. Not full tablet pad/button support or a gesture recognizer. Application compatibility varies, especially across XWayland. Hardware and application-to-application drags need further tests.
- **Recovery:** see the main README for optional WM state snapshots. Applications must save their own data. A Wayland autostart command can launch programs.

## Verification limits

Tested with Linux x86_64, wlroots 0.18 and headless Pixman. Native DRM, seat switching, tablet and touch hardware, real monitor arrangements, desktop portal streaming and LibreWolf on Asahi require hardware testing. This is development software. Native clients can decline resize requests. Early decoration and maximize configuration is now deferred until XDG initialization.

License: GPL-3.0-or-later; see the root LICENSE and native/tinywl-LICENSE. Bundled protocol XMLs retain upstream notices.
