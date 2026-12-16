#!/usr/bin/env bash
# Report actual Wayland processes, not the X11 backend with the same comm.
set -eu
found=0
for proc in /proc/[0-9]*; do
    [[ -O "$proc" ]] || continue
    exe=$(readlink "$proc/exe" 2>/dev/null) || continue
    case "${exe##*/}" in wanythingwm|'wanythingwm (deleted)') ;; *) continue;; esac
    echo "$exe (PID ${proc##*/})"
    grep -E '^(Rss|Pss|Pss_Anon|Pss_File|Pss_Shmem|SwapPss):' "$proc/smaps_rollup"
    found=1
done
if ((!found)); then echo 'No wanythingwm process found for this user.' >&2; exit 1; fi
