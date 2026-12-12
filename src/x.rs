// Minimal Xlib ABI. Event storage is 24 native longs per Xlib.h.
#![allow(non_snake_case)]
use std::ffi::{c_char, c_long, c_ulong, c_void};
pub type D = *mut c_void;
pub type W = c_ulong;
pub type L = c_long;
#[repr(C)]
pub struct Header {
    pub kind: i32,
    serial: W,
    send: i32,
    display: D,
    pub window: W,
}
#[repr(C)]
pub struct Input {
    pub head: Header,
    root: W,
    pub sub: W,
    time: W,
    x: i32,
    y: i32,
    pub rx: i32,
    pub ry: i32,
    pub state: u32,
    pub key: u32,
    same: i32,
}
#[repr(C)]
pub struct Changes {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    border: i32,
    above: W,
    detail: i32,
}
#[repr(C)]
pub struct Request {
    pub head: Header,
    pub window: W,
    pub changes: Changes,
    pub mask: W,
}
#[repr(C)]
pub struct Attr {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub border: i32,
    depth: i32,
    visual: D,
    root: W,
    pub class: i32,
    gravity: i32,
    win: i32,
    backing: i32,
    planes: W,
    pixel: W,
    save: i32,
    cmap: W,
    installed: i32,
    pub state: i32,
    all: L,
    your: L,
    propagate: L,
    pub redirect: i32,
    screen: D,
}
#[repr(C)]
pub struct Message {
    pub head: Header,
    pub atom: W,
    pub format: i32,
    pub data: [L; 5],
}
#[repr(C)]
pub struct Error {
    kind: i32,
    display: D,
    resource: W,
    serial: W,
    pub code: u8,
    pub request: u8,
    minor: u8,
}
#[repr(C)]
pub union Event {
    pub raw: [L; 24],
    pub kind: i32,
}
impl Event {
    pub unsafe fn input(&self) -> &Input {
        &*(self as *const _ as *const Input)
    }
    pub unsafe fn request(&mut self) -> &mut Request {
        &mut *(self as *mut _ as *mut Request)
    }
    pub unsafe fn message(&self) -> &Message {
        &*(self as *const _ as *const Message)
    }
}
#[link(name = "X11")]
extern "C" {
    pub fn XInitThreads() -> i32;
    pub fn XOpenDisplay(name: *const c_char) -> D;
    pub fn XDefaultRootWindow(d: D) -> W;
    pub fn XCreateFontCursor(d: D, shape: u32) -> W;
    pub fn XDefineCursor(d: D, window: W, cursor: W) -> i32;
    pub fn XFreeCursor(d: D, cursor: W) -> i32;
    pub fn XSetErrorHandler(
        f: extern "C" fn(D, &Error) -> i32,
    ) -> Option<extern "C" fn(D, &Error) -> i32>;
    pub fn XSelectInput(d: D, w: W, mask: L) -> i32;
    pub fn XSync(d: D, discard: i32) -> i32;
    pub fn XNextEvent(d: D, e: *mut Event) -> i32;
    pub fn XPending(d: D) -> i32;
    pub fn XPeekEvent(d: D, e: *mut Event) -> i32;
    pub fn XGetWindowAttributes(d: D, w: W, a: *mut Attr) -> i32;
    pub fn XQueryTree(d: D, w: W, r: *mut W, p: *mut W, children: *mut *mut W, n: *mut u32) -> i32;
    pub fn XFree(p: D) -> i32;
    pub fn XMapWindow(d: D, w: W) -> i32;
    pub fn XUnmapWindow(d: D, w: W) -> i32;
    pub fn XCreateSimpleWindow(
        d: D,
        parent: W,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        border: u32,
        border_pixel: W,
        background: W,
    ) -> W;
    pub fn XDestroyWindow(d: D, w: W) -> i32;
    pub fn XChangeWindowAttributes(d: D, w: W, mask: W, a: *mut SetAttr) -> i32;
    pub fn XMapRaised(d: D, w: W) -> i32;
    pub fn XQueryPointer(
        d: D,
        w: W,
        root: *mut W,
        child: *mut W,
        rx: *mut i32,
        ry: *mut i32,
        x: *mut i32,
        y: *mut i32,
        mask: *mut u32,
    ) -> i32;
    pub fn XMoveResizeWindow(d: D, w: W, x: i32, y: i32, width: u32, height: u32) -> i32;
    pub fn XSetWindowBorderWidth(d: D, w: W, width: u32) -> i32;
    pub fn XSetWindowBorder(d: D, w: W, color: W) -> i32;
    pub fn XRaiseWindow(d: D, w: W) -> i32;
    pub fn XSetInputFocus(d: D, w: W, revert: i32, time: W) -> i32;
    pub fn XStringToKeysym(s: *const c_char) -> W;
    pub fn XKeysymToKeycode(d: D, s: W) -> u8;
    pub fn XGrabKey(d: D, k: i32, m: u32, w: W, owner: i32, p: i32, b: i32) -> i32;
    pub fn XUngrabKey(d: D, k: i32, m: u32, w: W) -> i32;
    pub fn XGrabButton(
        d: D,
        k: u32,
        m: u32,
        w: W,
        owner: i32,
        mask: u32,
        p: i32,
        b: i32,
        confine: W,
        cursor: W,
    ) -> i32;
    pub fn XUngrabButton(d: D, k: u32, m: u32, w: W) -> i32;
    pub fn XAllowEvents(d: D, mode: i32, time: W) -> i32;
    pub fn XConfigureWindow(d: D, w: W, mask: u32, c: *mut Changes) -> i32;
    pub fn XInternAtom(d: D, name: *const c_char, only: i32) -> W;
    pub fn XGetWMProtocols(d: D, w: W, list: *mut *mut W, n: *mut i32) -> i32;
    pub fn XSendEvent(d: D, w: W, propagate: i32, mask: L, event: *mut Event) -> i32;
    pub fn XCloseDisplay(d: D) -> i32;
    pub fn XGetTransientForHint(d: D, w: W, parent: *mut W) -> i32;
    pub fn XGetWindowProperty(
        d: D,
        w: W,
        property: W,
        offset: L,
        length: L,
        delete: i32,
        typ: W,
        actual: *mut W,
        format: *mut i32,
        count: *mut W,
        remaining: *mut W,
        data: *mut *mut u8,
    ) -> i32;
}

#[repr(C)]
pub struct SetAttr {
    background_pixmap: W,
    background_pixel: W,
    border_pixmap: W,
    border_pixel: W,
    bit_gravity: i32,
    win_gravity: i32,
    backing_store: i32,
    backing_planes: W,
    backing_pixel: W,
    save_under: i32,
    event_mask: L,
    do_not_propagate_mask: L,
    pub override_redirect: i32,
    colormap: W,
    cursor: W,
}

// ICCCM synthetic ConfigureNotify for geometry requests constrained by the WM.
#[repr(C)]
struct ConfigureNotify {
    head: Header,
    window: W,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    border: i32,
    above: W,
    redirect: i32,
}
pub unsafe fn notify_geometry(d: D, id: W, rect: crate::layout::Rect, border: i64) {
    let mut event = Event { raw: [0; 24] };
    let m = &mut *(&mut event as *mut Event as *mut ConfigureNotify);
    m.head.kind = 22;
    m.head.window = id;
    m.window = id;
    m.x = rect.x as i32;
    m.y = rect.y as i32;
    m.w = rect.w as i32;
    m.h = rect.h as i32;
    m.border = border as i32;
    XSendEvent(d, id, 0, 1 << 17, &mut event);
}
