#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-target/wanythingwm-smoke}
mkdir -p "$out"
scanner=${WAYLAND_SCANNER:-wayland-scanner}
gen(){ "$scanner" client-header "$1" "$out/$2-client.h"; "$scanner" private-code "$1" "$out/$2-code.c"; }
gen protocol/xdg-shell.xml xdg
gen protocol/ext-session-lock-v1.xml lock
gen protocol/xdg-decoration-unstable-v1.xml deco
gen protocol/wlr-layer-shell-unstable-v1.xml layer
gen protocol/virtual-keyboard-unstable-v1.xml vk
gen protocol/wlr-virtual-pointer-unstable-v1.xml vp
# Override only for nonstandard sysroots.
read -ra inc <<< "${ANYTHINGWM_TEST_CFLAGS:-$(pkg-config --cflags wayland-client xkbcommon)}"
read -ra libs <<< "${ANYTHINGWM_TEST_LIBS:-$(pkg-config --libs wayland-client xkbcommon)}"
"${CC:-cc}" -std=c11 -O2 -Wall -Wno-unused-parameter -Wno-misleading-indentation -I"$out" "${inc[@]}" tests/client.c "$out"/*-code.c "${libs[@]}" -o "$out/client"
