#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
for cmd in Xephyr xauth mcookie xdpyinfo; do
    command -v "$cmd" >/dev/null || { echo "Install $cmd for preview mode" >&2; exit 1; }
done
: "${DISPLAY:?Run from an existing X11 session}"
if [[ ! -x target/release/xanythingwm ]]; then cargo build --release --offline; fi
tmp=$(mktemp -d)
cleanup(){
    if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; wait "$server" || true; fi
    rm -rf "$tmp"
}
trap cleanup EXIT
for n in {80..199};do
    if [[ ! -e /tmp/.X$n-lock && ! -e /tmp/.X11-unix/X$n ]];then
        nested=:$n
        break
    fi
done
: "${nested:?No free display number}"
touch "$tmp/auth"
xauth -f "$tmp/auth" add "$nested" . "$(mcookie)"
Xephyr "$nested" -screen 1120x700 -nolisten tcp -auth "$tmp/auth" -noreset -title 'AnythingWM preview' &
server=$!
export DISPLAY=$nested XAUTHORITY=$tmp/auth
for _ in {1..60};do
    kill -0 "$server" || exit 1
    if xdpyinfo >/dev/null 2>&1;then break;fi
    sleep .05
done
xdpyinfo >/dev/null
if command -v xmessage >/dev/null;then
    for msg in 'Super + 1 / 2 / 3 / 4    Canva / Float / Dynamic / Mono' 'Super + N / Y / D    Scroll / Split / Master' 'Super + Return    Terminal     |     Super + Shift + Escape    Quit';do
        xmessage -geometry 460x130 -title AnythingWM "$msg" &
    done
fi
./target/release/xanythingwm
