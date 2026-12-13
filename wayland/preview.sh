#!/usr/bin/env bash
# Run AnythingWM nested without replacing a running desktop.
set -euo pipefail
cd "$(dirname "$0")"
if [[ ! -x ../target/release/wanythingwm ]]; then cargo build --no-default-features --features wayland --release --offline; fi
if [[ -n ${WAYLAND_DISPLAY:-} ]]; then
    exec ../target/release/wanythingwm --nested-wayland
elif [[ -n ${DISPLAY:-} ]]; then
    exec ../target/release/wanythingwm --nested-x11
else
    echo 'Run preview inside an existing X11 or Wayland session; use wanythingwm on a text TTY.' >&2; exit 1
fi
