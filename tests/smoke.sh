#!/usr/bin/env bash
# Run only under an isolated 1200x800 X server.
set -eu
if [[ ${1:-} != --isolated ]]; then
    exec xvfb-run -a -s '-screen 0 1200x800x24 -nolisten tcp' bash "$0" --isolated
fi
wm=${WM:-./target/release/xanythingwm}
tmp=$(mktemp -d)
export XDG_CONFIG_HOME=$tmp
export XDG_CACHE_HOME=$tmp/cache
mkdir "$tmp/anythingwm"
trap 'kill ${pid:-} ${apps:-} 2>/dev/null || true; rm -rf "$tmp"' EXIT
[[ $(xdotool getdisplaygeometry) == '1200 800' ]]
launch() {
    xmessage -title "test$1" -geometry 300x200 "$1" &
    apps="${apps:-} $!"
    sleep .13
}
launch a
"$wm" & pid=$!
sleep .2
kill -0 "$pid"
[[ $(cat "/proc/$pid/comm") == anythingWM ]]
if "$wm" 2>"$tmp/error"; then exit 1;fi
grep -q 'Another WM' "$tmp/error"
for i in b c d;do launch "$i";done
key(){ xdotool key "super+$1";sleep .07; }
check(){
    local tree
    tree=$(xwininfo -root -tree | grep "\"test$1\"")
    if ! grep -Fq -- "$2" <<< "$tree"; then echo "Expected $2, got $tree"; exit 1;fi
}
check a '654x780+8+8'
xdotool mousemove 840 100 keydown Super_L mousedown 1 mousemove 120 200 sleep .08 mouseup 1 keyup Super_L
sleep .1
check b '654x780+8+8'
xdotool mousemove 120 200 keydown Super_L mousedown 1 mousemove 840 100 sleep .08 mouseup 1 keyup Super_L
sleep .1
check a '654x780+8+8'
xdotool mousemove 900 690 click 1
sleep .1
key y;check c '251x384+674+404'
key n;check d '659x780+529+8'
key 4;check d '1200x800+0+0'
key 2;check d '296x196+522+372'
drag(){
    xdotool mousemove "$1" "$2" keydown Super_L mousedown "$3" mousemove "$4" "$5" sleep .08 mouseup "$3" keyup Super_L
    sleep .08
}
drag 570 400 1 670 450;check d '296x196+622+422'
drag 680 460 3 710 500;check d '326x236+622+422'
key 1;check d '296x196+522+372'
key Right;check d '296x196+342+372'
drag 100 100 1 200 200;check d '296x196+442+472'
key 2;check d '326x236+622+422'
key 1;check d '296x196+442+472'
for i in {1..8};do key Right;done
launch e
check e '296x196+546+396'
key Shift+Tab
check d '296x196+450+300'
key d
xdotool mousemove 150 250 click 1
sleep .1
[[ $(xdotool getwindowfocus getwindowname) == testa ]]
# Verify that the first click also unfreezes the pointer. The previous
# ReplayKeyboard bug appeared after focus had already changed.
xdotool mousemove 1000 100 click 1
sleep .1
[[ $(xdotool getwindowfocus getwindowname) == testb ]]
xdotool mousemove 150 250 click 1
sleep .1
[[ $(xdotool getwindowfocus getwindowname) == testa ]]
alt(){ xdotool key "alt+$1";sleep .1; }
mapped(){
    xwininfo -name "test$1" | grep -q "Map State: IsViewable"
}
hidden(){
    xwininfo -name "test$1" | grep -q "Map State: IsUnMapped"
}
alt Shift+2;hidden a; mapped b
alt 2;mapped a;hidden b;check a '1180x780+8+8'
[[ $(xdotool getwindowfocus getwindowname) == testa ]]
alt 9;hidden a;hidden d
launch f;mapped f;check f '1180x780+8+8'
alt Shift+7;hidden f
alt 7;mapped f
alt 1;mapped b;hidden a;hidden f
key 1;mapped a;mapped f
key 3;hidden a;hidden f;mapped b
alt 2;mapped a
alt Shift+1;hidden a
alt 1;mapped a;mapped b
key 1
key Home
if command -v dmenu >/dev/null && command -v dmenu_path >/dev/null; then
    menu_visible(){ xwininfo -root -tree | grep -q '("dmenu" "dmenu")'; }
    wait_menu(){ for _ in {1..50};do if menu_visible;then return;fi;sleep .1;done;return 1; }
    # Real dmenu: cancellation must not launch or reserve geometry.
    drag 40 80 3 200 250
    wait_menu
    xdotool key Escape
    for _ in {1..50};do if ! menu_visible;then break;fi;sleep .1;done
    sleep .3
    launch g
    mapped g;check g '296x196+594+444'
    # Reverse-direction drag, then select a command that creates a real X client.
    drag 900 600 3 520 340
    wait_menu
    xdotool type 'xmessage -title testregion -geometry 300x200 selected'
    xdotool key shift+Return
    for _ in {1..40};do
        if xwininfo -name testregion >/dev/null 2>&1;then break;fi
        sleep .1
    done
    check region '376x256+520+340'
    xdotool mousemove 0 0 keydown Super_L click 5 keyup Super_L
    sleep .12
    check region '300x204+416+272'
    key equal;check region '376x256+520+340'
    key minus;key 0;check region '376x256+520+340'
    key minus
    drag 100 100 3 300 260
    wait_menu
    xdotool type 'xmessage -title testzoom -geometry 300x200 zoomed'
    xdotool key shift+Return
    for _ in {1..40};do
        if xwininfo -name testzoom >/dev/null 2>&1;then break;fi
        sleep .1
    done
    check zoom '196x156+100+100'
    key q;sleep .15
    if xwininfo -name testzoom >/dev/null 2>&1;then exit 1;fi
    xdotool mousemove 0 0
    key 0;check region '376x256+520+340'
    drag 100 100 1 150 130;check region '376x256+570+370'
    key 3;key 1;check region '376x256+570+370'
    xdotool mousemove 700 450 click 1;key q
    sleep .1
    if xwininfo -name testregion >/dev/null 2>&1;then exit 1;fi
    xdotool mousemove 600 450 click 1
fi
key d
xdotool mousemove 150 250 click 1
sleep .1
echo 'gap=20' >"$tmp/anythingwm/config"
key Shift+r;check a '+20+20'
echo 'gap=bad' >"$tmp/anythingwm/config"
key Shift+r;check a '+20+20'
key q;sleep .15
if xwininfo -root -tree|grep -q '"testa"'; then exit 1;fi
if [[ -r /proc/$pid/smaps_rollup ]]; then
    grep -E '^(Rss|Pss):' /proc/$pid/smaps_rollup
    [[ $(awk '/^Threads:/{print $2}' /proc/$pid/status) == 1 ]]
    ticks(){ awk '{print $14+$15}' "/proc/$pid/stat"; }
    before=$(ticks); sleep 2;echo "Idle CPU ticks over 2s: $(($(ticks)-before))"
fi
key Shift+Escape
wait "$pid"
pid=
echo 'X11 smoke test passed'
