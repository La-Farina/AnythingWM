"""Exercise actual X11 click delivery and focus for each mode on an isolated server."""
import ctypes as c
import os
import subprocess
import sys
import tempfile
import time

X = c.CDLL("libX11.so.6")
T = c.CDLL("libXtst.so.6")
D, W, I, U = c.c_void_p, c.c_ulong, c.c_int, c.c_uint

def bind(lib, name, result, *args):
    f = getattr(lib, name)
    f.restype, f.argtypes = result, args
    return f

open_display = bind(X, "XOpenDisplay", D, c.c_char_p)
root_window = bind(X, "XDefaultRootWindow", W, D)
create_window = bind(X, "XCreateSimpleWindow", W, D, W, I, I, U, U, U, W, W)
select_input = bind(X, "XSelectInput", I, D, W, c.c_long)
map_window = bind(X, "XMapWindow", I, D, W)
sync = bind(X, "XSync", I, D, I)
close = bind(X, "XCloseDisplay", I, D)
pending = bind(X, "XPending", I, D)
focus_query = bind(X, "XGetInputFocus", I, D, c.POINTER(W), c.POINTER(I))
geometry = bind(X, "XGetGeometry", I, D, W, c.POINTER(W), c.POINTER(I), c.POINTER(I),
                c.POINTER(U), c.POINTER(U), c.POINTER(U), c.POINTER(U))

class Header(c.Structure):
    _fields_ = [("kind", I), ("serial", W), ("send", I), ("display", D), ("window", W)]
class Event(c.Union):
    _fields_ = [("kind", I), ("header", Header), ("raw", c.c_long * 24)]
next_event = bind(X, "XNextEvent", I, D, c.POINTER(Event))
motion = bind(T, "XTestFakeMotionEvent", I, D, I, I, I, W)
button = bind(T, "XTestFakeButtonEvent", I, D, U, I, W)

with tempfile.TemporaryDirectory() as conf:
    env = dict(os.environ, XDG_CONFIG_HOME=conf)
    wm = subprocess.Popen([sys.argv[1]], env=env)
    d = None
    try:
        time.sleep(.25)
        assert wm.poll() is None, "WM did not start"
        d = open_display(None)
        assert d
        root = root_window(d)
        wins = []
        for _ in range(2):
            w = create_window(d, root, 0, 0, 300, 200, 0, 0, 0x303030)
            select_input(d, w, (1 << 2) | (1 << 3))
            map_window(d, w)
            sync(d, 0)
            time.sleep(.15)
            wins.append(w)
        a, b = wins
        def focused():
            w, revert = W(), I()
            focus_query(d, c.byref(w), c.byref(revert))
            return w.value
        def key(k):
            subprocess.run(["xdotool", "key", k], check=True)
            time.sleep(.12)
        def rect(w):
            r, x, y, width, height, border, depth = W(), I(), I(), U(), U(), U(), U()
            assert geometry(d, w, c.byref(r), c.byref(x), c.byref(y), c.byref(width),
                            c.byref(height), c.byref(border), c.byref(depth))
            return x.value + border.value, y.value + border.value, width.value, height.value
        def point(target, other):
            x, y, w, h = rect(target)
            ox, oy, ow, oh = rect(other)
            for px, py in [(x+4,y+4), (x+w-5,y+h-5), (x+w-5,y+4), (x+4,y+h-5)]:
                if 0 <= px < 1200 and 0 <= py < 800 and not (ox-2 <= px < ox+ow+2 and oy-2 <= py < oy+oh+2):
                    return px, py
            raise AssertionError("No exposed area")
        def drain():
            ev, result = Event(), []
            sync(d, 0)
            while pending(d):
                next_event(d, c.byref(ev))
                result.append((ev.kind, ev.header.window))
            return result
        def click(target, pos):
            drain()
            px, py = pos
            motion(d, -1, px, py, 0)
            button(d, 1, 1, 0)
            button(d, 1, 0, 0)
            sync(d, 0)
            time.sleep(.15)
            assert focused() == target, "Click did not focus the target"
            got = drain()
            assert (4, target) in got and (5, target) in got, f"Application click frozen or lost: {got}"
        assert focused() == b
        for label, shortcut in [("Dynamic dwm", "super+d"), ("Float", "super+2"), ("Canva", "super+1"),
                                ("Dynamic hypr", "super+y"), ("Dynamic niri", "super+n")]:
            key(shortcut)
            for _ in range(3):
                for target, other in [(a, b), (b, a)]:
                    click(target, point(target, other))
            print(label + ": alternating clicks delivered and focused", flush=True)
        key("super+4")
        for _ in range(3):
            key("super+Tab")
            target = focused()
            assert target in wins
            click(target, (100, 100))
        print("Mono: keyboard focus changes and ordinary clicks delivered", flush=True)
    finally:
        if d:
            close(d)
        wm.terminate()
        wm.wait(timeout=3)
