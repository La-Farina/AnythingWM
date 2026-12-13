#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
(( EUID != 0 )) || { echo "Run as a normal user."; exit 1; }
case ${1:-both} in
  both) features=x11,wayland; bins=(xanythingwm wanythingwm);;
  x11) features=x11; bins=(xanythingwm);;
  wayland) features=wayland; bins=(wanythingwm);;
  *) echo "Usage: bash install.sh [both|x11|wayland]"; exit 1;;
esac
args=(--offline --locked --no-default-features --features "$features")
cargo test "${args[@]}"
cargo build --release "${args[@]}"
bin=${CARGO_INSTALL_ROOT:-${CARGO_HOME:-$HOME/.cargo}}/bin
cfg=${XDG_CONFIG_HOME:-$HOME/.config}
mkdir -p "$bin" "$cfg/anythingwm"
if [[ $features == *wayland* && ! -e $cfg/anythingwm/wayland.conf ]]; then
    if [[ -f $cfg/wayport/config ]]; then
        sed 's/WAYPORT_BIN/ANYTHINGWM_BIN/g' "$cfg/wayport/config" > "$cfg/anythingwm/wayland.conf"
    else
        cp wayland/config "$cfg/anythingwm/wayland.conf"
    fi
fi
for name in "${bins[@]}"; do
    exe="${CARGO_TARGET_DIR:-target}/release/$name"
    "$exe" --check
    "$exe" --version
done
for name in "${bins[@]}"; do
    exe="${CARGO_TARGET_DIR:-target}/release/$name"
    tmp=$(mktemp "$bin/.$name.XXXXXX")
    install -m755 "$exe" "$tmp"
    mv -fT "$tmp" "$bin/$name"
    echo "Installed $bin/$name"
done
echo "Old executables and startup files were left untouched. Use the new commands."
