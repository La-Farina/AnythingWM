// Thin XCB backend. Keep the WM-facing event representation separate from X11 wire packets.
#![allow(non_snake_case)]
use std::{
    ffi::{c_char, c_long, c_ulong, c_void, CStr},
    ptr::null_mut,
};
pub type D = *mut Connection;
pub type W = c_ulong;
pub type L = c_long;
// XAllowEvents mode from X11/X.h. Replay the click that activated a
// synchronous pointer grab and resume pointer input.
pub const REPLAY_POINTER: i32 = 2;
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
    pub class: i32,
    pub state: i32,
    pub redirect: i32,
}
#[repr(C)]
pub struct Message {
    pub head: Header,
    pub atom: W,
    pub format: i32,
    pub data: [L; 5],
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
#[repr(C)]
#[derive(Clone, Copy)]
struct Cookie {
    sequence: u32,
}
#[repr(C)]
struct ScreenIter {
    data: *mut u8,
    rem: i32,
    index: i32,
}
pub struct Connection {
    raw: *mut c_void,
    root: u32,
    first: u8,
    count: u8,
    keymap: *mut u8,
    queued: *mut u8,
}
#[link(name = "xcb")]
extern "C" {
    fn xcb_connect(name: *const c_char, screen: *mut i32) -> *mut c_void;
    fn xcb_connection_has_error(c: *mut c_void) -> i32;
    fn xcb_disconnect(c: *mut c_void);
    fn xcb_get_file_descriptor(c: *mut c_void) -> i32;
    fn xcb_flush(c: *mut c_void) -> i32;
    fn xcb_generate_id(c: *mut c_void) -> u32;
    fn xcb_setup_roots_iterator(setup: *const u8) -> ScreenIter;
    fn xcb_screen_next(iter: *mut ScreenIter);
    fn xcb_request_check(c: *mut c_void, cookie: Cookie) -> *mut u8;
    fn xcb_wait_for_event(c: *mut c_void) -> *mut u8;
    fn xcb_poll_for_event(c: *mut c_void) -> *mut u8;
    fn xcb_change_window_attributes(
        c: *mut c_void,
        window: u32,
        value_mask: u32,
        value_list: *const c_void,
    ) -> Cookie;
    fn xcb_change_window_attributes_checked(
        c: *mut c_void,
        window: u32,
        value_mask: u32,
        value_list: *const c_void,
    ) -> Cookie;
    fn xcb_configure_window(
        c: *mut c_void,
        window: u32,
        value_mask: u16,
        value_list: *const c_void,
    ) -> Cookie;
    fn xcb_create_window(
        c: *mut c_void,
        depth: u8,
        wid: u32,
        parent: u32,
        x: i16,
        y: i16,
        width: u16,
        height: u16,
        border_width: u16,
        _class: u16,
        visual: u32,
        value_mask: u32,
        value_list: *const c_void,
    ) -> Cookie;
    fn xcb_map_window(c: *mut c_void, window: u32) -> Cookie;
    fn xcb_unmap_window(c: *mut c_void, window: u32) -> Cookie;
    fn xcb_destroy_window(c: *mut c_void, window: u32) -> Cookie;
    fn xcb_grab_key(
        c: *mut c_void,
        owner_events: u8,
        grab_window: u32,
        modifiers: u16,
        key: u8,
        pointer_mode: u8,
        keyboard_mode: u8,
    ) -> Cookie;
    fn xcb_ungrab_key(c: *mut c_void, key: u8, grab_window: u32, modifiers: u16) -> Cookie;
    fn xcb_grab_button(
        c: *mut c_void,
        owner_events: u8,
        grab_window: u32,
        event_mask: u16,
        pointer_mode: u8,
        keyboard_mode: u8,
        confine_to: u32,
        cursor: u32,
        button: u8,
        modifiers: u16,
    ) -> Cookie;
    fn xcb_ungrab_button(c: *mut c_void, button: u8, grab_window: u32, modifiers: u16) -> Cookie;
    fn xcb_allow_events(c: *mut c_void, mode: u8, time: u32) -> Cookie;
    fn xcb_set_input_focus(c: *mut c_void, revert_to: u8, focus: u32, time: u32) -> Cookie;
    fn xcb_open_font(c: *mut c_void, fid: u32, name_len: u16, name: *const u8) -> Cookie;
    fn xcb_close_font(c: *mut c_void, font: u32) -> Cookie;
    fn xcb_create_glyph_cursor(
        c: *mut c_void,
        cid: u32,
        source_font: u32,
        mask_font: u32,
        source_char: u16,
        mask_char: u16,
        fore_red: u16,
        fore_green: u16,
        fore_blue: u16,
        back_red: u16,
        back_green: u16,
        back_blue: u16,
    ) -> Cookie;
    fn xcb_free_cursor(c: *mut c_void, cursor: u32) -> Cookie;
    fn xcb_get_window_attributes(c: *mut c_void, window: u32) -> Cookie;
    fn xcb_get_window_attributes_reply(c: *mut c_void, cookie: Cookie, e: *mut *mut u8) -> *mut u8;
    fn xcb_get_geometry(c: *mut c_void, drawable: u32) -> Cookie;
    fn xcb_get_geometry_reply(c: *mut c_void, cookie: Cookie, e: *mut *mut u8) -> *mut u8;
    fn xcb_query_tree(c: *mut c_void, window: u32) -> Cookie;
    fn xcb_query_tree_reply(c: *mut c_void, cookie: Cookie, e: *mut *mut u8) -> *mut u8;
    fn xcb_intern_atom(
        c: *mut c_void,
        only_if_exists: u8,
        name_len: u16,
        name: *const u8,
    ) -> Cookie;
    fn xcb_intern_atom_reply(c: *mut c_void, cookie: Cookie, e: *mut *mut u8) -> *mut u8;
    fn xcb_get_property(
        c: *mut c_void,
        _delete: u8,
        window: u32,
        property: u32,
        _type: u32,
        long_offset: u32,
        long_length: u32,
    ) -> Cookie;
    fn xcb_get_property_reply(c: *mut c_void, cookie: Cookie, e: *mut *mut u8) -> *mut u8;
    fn xcb_query_pointer(c: *mut c_void, window: u32) -> Cookie;
    fn xcb_query_pointer_reply(c: *mut c_void, cookie: Cookie, e: *mut *mut u8) -> *mut u8;
    fn xcb_get_keyboard_mapping(c: *mut c_void, first_keycode: u8, count: u8) -> Cookie;
    fn xcb_get_keyboard_mapping_reply(c: *mut c_void, cookie: Cookie, e: *mut *mut u8) -> *mut u8;
    fn xcb_send_event(
        c: *mut c_void,
        propagate: u8,
        destination: u32,
        event_mask: u32,
        event: *const u8,
    ) -> Cookie;
    fn xcb_get_setup(c: *mut c_void) -> *const u8;
}
extern "C" {
    fn free(p: *mut c_void);
    fn malloc(n: usize) -> *mut c_void;
}
unsafe fn u16_at(p: *const u8, offset: usize) -> u16 {
    p.add(offset).cast::<u16>().read_unaligned()
}
unsafe fn i16_at(p: *const u8, offset: usize) -> i32 {
    u16_at(p, offset) as i16 as i32
}
unsafe fn u32_at(p: *const u8, offset: usize) -> u32 {
    p.add(offset).cast::<u32>().read_unaligned()
}
unsafe fn wid(p: *const u8, offset: usize) -> W {
    u32_at(p, offset) as W
}
pub unsafe fn XOpenDisplay(name: *const c_char) -> D {
    let mut screen = 0;
    let raw = xcb_connect(name, &mut screen);
    if raw.is_null() {
        return null_mut();
    }
    if xcb_connection_has_error(raw) != 0 {
        xcb_disconnect(raw);
        return null_mut();
    }
    let setup = xcb_get_setup(raw);
    let mut iter = xcb_setup_roots_iterator(setup);
    if screen < 0 || screen >= iter.rem {
        xcb_disconnect(raw);
        return null_mut();
    }
    for _ in 0..screen {
        xcb_screen_next(&mut iter);
    }
    if iter.rem < 1 || iter.data.is_null() {
        xcb_disconnect(raw);
        return null_mut();
    }
    let first = *setup.add(34);
    let count = (*setup.add(35)).saturating_sub(first).saturating_add(1);
    Box::into_raw(Box::new(Connection {
        raw,
        root: u32_at(iter.data, 0),
        first,
        count,
        keymap: null_mut(),
        queued: null_mut(),
    }))
}
pub unsafe fn XDefaultRootWindow(d: D) -> W {
    (*d).root as W
}
pub unsafe fn XConnectionNumber(d: D) -> i32 {
    xcb_get_file_descriptor((*d).raw)
}
pub unsafe fn claim_root(d: D, w: W, mask: L) -> bool {
    let cookie = xcb_change_window_attributes_checked(
        (*d).raw,
        w as u32,
        1 << 11,
        (&(mask as u32) as *const u32).cast(),
    );
    let e = xcb_request_check((*d).raw, cookie);
    if e.is_null() {
        true
    } else {
        free(e.cast());
        false
    }
}
pub unsafe fn arrow_cursor(d: D) -> W {
    let c = (*d).raw;
    let font = xcb_generate_id(c);
    let cursor = xcb_generate_id(c);
    xcb_open_font(c, font, 6, b"cursor".as_ptr());
    xcb_create_glyph_cursor(c, cursor, font, font, 68, 69, 0, 0, 0, 65535, 65535, 65535);
    xcb_close_font(c, font);
    cursor as W
}
unsafe fn attribute(d: D, w: W, mask: u32, value: u32) {
    xcb_change_window_attributes((*d).raw, w as u32, mask, (&value as *const u32).cast());
}
pub unsafe fn XDefineCursor(d: D, w: W, cursor: W) {
    attribute(d, w, 1 << 14, cursor as u32);
}
pub unsafe fn XSetWindowBorder(d: D, w: W, color: W) {
    attribute(d, w, 1 << 3, color as u32);
}
pub unsafe fn XFreeCursor(d: D, cursor: W) {
    xcb_free_cursor((*d).raw, cursor as u32);
}
pub unsafe fn XCloseDisplay(d: D) {
    let d = Box::from_raw(d);
    free(d.keymap.cast());
    free(d.queued.cast());
    xcb_flush(d.raw);
    xcb_disconnect(d.raw);
}
pub unsafe fn XFree(p: *mut c_void) {
    free(p);
}

unsafe fn decode(d: D, p: *const u8, e: *mut Event) {
    (*e).raw = [0; 24];
    let kind = (*p & 127) as i32;
    (*e).kind = kind;
    match kind {
        0 => {
            let code = *p.add(1);
            if code != 3 {
                eprintln!("X error {} on request {}", code, *p.add(10));
            }
        }
        2 | 3 | 4 | 5 | 6 => {
            let k = &mut *(e.cast::<Input>());
            k.head.window = wid(p, 12);
            k.root = wid(p, 8);
            k.sub = wid(p, 16);
            k.time = wid(p, 4);
            k.rx = i16_at(p, 20);
            k.ry = i16_at(p, 22);
            k.x = i16_at(p, 24);
            k.y = i16_at(p, 26);
            k.state = u16_at(p, 28) as u32;
            k.key = *p.add(1) as u32;
            k.same = *p.add(30) as i32;
        }
        17 | 18 | 20 | 22 | 23 => {
            let r = &mut *(e.cast::<Request>());
            r.head.window = wid(p, 4);
            r.window = wid(p, 8);
            if kind == 23 {
                r.changes.above = wid(p, 12);
                r.changes.x = i16_at(p, 16);
                r.changes.y = i16_at(p, 18);
                r.changes.w = u16_at(p, 20) as i32;
                r.changes.h = u16_at(p, 22) as i32;
                r.changes.border = u16_at(p, 24) as i32;
                r.changes.detail = *p.add(1) as i32;
                r.mask = u16_at(p, 26) as W;
            }
        }
        33 => {
            let m = &mut *(e.cast::<Message>());
            m.head.window = wid(p, 4);
            m.atom = wid(p, 8);
            m.format = *p.add(1) as i32;
            if m.format == 32 {
                for i in 0..5 {
                    m.data[i] = u32_at(p, 12 + i * 4) as i32 as L;
                }
            }
        }
        _ => {}
    }
    let _ = d;
}
pub unsafe fn XPending(d: D) -> i32 {
    xcb_flush((*d).raw);
    if (*d).queued.is_null() {
        (*d).queued = xcb_poll_for_event((*d).raw);
    }
    if (*d).queued.is_null() && xcb_connection_has_error((*d).raw) != 0 {
        eprintln!("X11 connection closed");
        std::process::exit(1);
    }
    (!(*d).queued.is_null()) as i32
}
pub unsafe fn XPeekEvent(d: D, e: *mut Event) {
    if XPending(d) > 0 {
        decode(d, (*d).queued, e);
    }
}
pub unsafe fn XNextEvent(d: D, e: *mut Event) {
    xcb_flush((*d).raw);
    let mut p = std::mem::replace(&mut (*d).queued, null_mut());
    if p.is_null() {
        p = xcb_wait_for_event((*d).raw);
    }
    if p.is_null() {
        eprintln!("X11 connection closed");
        std::process::exit(1);
    }
    decode(d, p, e);
    free(p.cast());
}
pub unsafe fn XGetWindowAttributes(d: D, w: W, a: *mut Attr) -> i32 {
    let c = (*d).raw;
    let ac = xcb_get_window_attributes(c, w as u32);
    let gc = xcb_get_geometry(c, w as u32);
    let ar = xcb_get_window_attributes_reply(c, ac, null_mut());
    let gr = xcb_get_geometry_reply(c, gc, null_mut());
    let ok = !ar.is_null() && !gr.is_null();
    if ok {
        (*a).class = u16_at(ar, 12) as i32;
        (*a).state = *ar.add(26) as i32;
        (*a).redirect = *ar.add(27) as i32;
        (*a).x = i16_at(gr, 12);
        (*a).y = i16_at(gr, 14);
        (*a).w = u16_at(gr, 16) as i32;
        (*a).h = u16_at(gr, 18) as i32;
        (*a).border = u16_at(gr, 20) as i32;
    }
    free(ar.cast());
    free(gr.cast());
    ok as i32
}
unsafe fn copy_windows(p: *const u8, n: usize) -> *mut W {
    if n == 0 {
        return null_mut();
    }
    let out = malloc(n * std::mem::size_of::<W>()).cast::<W>();
    if !out.is_null() {
        for i in 0..n {
            out.add(i).write(wid(p, i * 4));
        }
    }
    out
}
pub unsafe fn XQueryTree(
    d: D,
    w: W,
    r: *mut W,
    parent: *mut W,
    children: *mut *mut W,
    n: *mut u32,
) -> i32 {
    let c = (*d).raw;
    let p = xcb_query_tree_reply(c, xcb_query_tree(c, w as u32), null_mut());
    if p.is_null() {
        return 0;
    }
    *r = wid(p, 8);
    *parent = wid(p, 12);
    *n = u16_at(p, 16) as u32;
    *children = copy_windows(p.add(32), *n as usize);
    free(p.cast());
    1
}
pub unsafe fn XMapWindow(d: D, w: W) {
    xcb_map_window((*d).raw, w as u32);
}
pub unsafe fn XUnmapWindow(d: D, w: W) {
    xcb_unmap_window((*d).raw, w as u32);
}
pub unsafe fn XDestroyWindow(d: D, w: W) {
    xcb_destroy_window((*d).raw, w as u32);
}
pub unsafe fn XCreateSimpleWindow(
    d: D,
    parent: W,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    border: u32,
    border_pixel: W,
    background: W,
) -> W {
    let c = (*d).raw;
    let id = xcb_generate_id(c);
    let vals = [background as u32, border_pixel as u32];
    xcb_create_window(
        c,
        0,
        id,
        parent as u32,
        x as i16,
        y as i16,
        w as u16,
        h as u16,
        border as u16,
        1,
        0,
        2 | 8,
        vals.as_ptr().cast(),
    );
    id as W
}
#[repr(C)]
pub struct SetAttr {
    pub override_redirect: i32,
}
pub unsafe fn XChangeWindowAttributes(d: D, w: W, mask: W, a: *mut SetAttr) {
    debug_assert_eq!(mask, 1 << 9);
    attribute(d, w, mask as u32, (*a).override_redirect as u32);
}
pub unsafe fn XMapRaised(d: D, w: W) {
    XRaiseWindow(d, w);
    XMapWindow(d, w);
}
pub unsafe fn XQueryPointer(
    d: D,
    w: W,
    root: *mut W,
    child: *mut W,
    rx: *mut i32,
    ry: *mut i32,
    x: *mut i32,
    y: *mut i32,
    mask: *mut u32,
) -> i32 {
    let c = (*d).raw;
    let p = xcb_query_pointer_reply(c, xcb_query_pointer(c, w as u32), null_mut());
    if p.is_null() {
        return 0;
    }
    *root = wid(p, 8);
    *child = wid(p, 12);
    *rx = i16_at(p, 16);
    *ry = i16_at(p, 18);
    *x = i16_at(p, 20);
    *y = i16_at(p, 22);
    *mask = u16_at(p, 24) as u32;
    let same = *p.add(1) as i32;
    free(p.cast());
    same
}
unsafe fn configure(d: D, w: W, mask: u16, values: &[u32]) {
    xcb_configure_window((*d).raw, w as u32, mask, values.as_ptr().cast());
}
pub unsafe fn XMoveResizeWindow(d: D, w: W, x: i32, y: i32, width: u32, height: u32) {
    configure(d, w, 15, &[x as u32, y as u32, width, height]);
}
pub unsafe fn XSetWindowBorderWidth(d: D, w: W, width: u32) {
    configure(d, w, 16, &[width]);
}
pub unsafe fn XRaiseWindow(d: D, w: W) {
    configure(d, w, 64, &[0]);
}
pub unsafe fn XSetInputFocus(d: D, w: W, revert: i32, time: W) {
    xcb_set_input_focus((*d).raw, revert as u8, w as u32, time as u32);
}
pub unsafe fn XConfigureWindow(d: D, w: W, mask: u32, c: *mut Changes) {
    let c = &*c;
    let all = [
        c.x as u32,
        c.y as u32,
        c.w as u32,
        c.h as u32,
        c.border as u32,
        c.above as u32,
        c.detail as u32,
    ];
    let mut vals = [0; 7];
    let mut i = 0;
    for (j, v) in all.into_iter().enumerate() {
        if mask & (1 << j) != 0 {
            vals[i] = v;
            i += 1;
        }
    }
    configure(d, w, mask as u16, &vals[..i]);
}
pub unsafe fn refresh_keys(d: D) {
    free((*d).keymap.cast());
    let c = (*d).raw;
    (*d).keymap = xcb_get_keyboard_mapping_reply(
        c,
        xcb_get_keyboard_mapping(c, (*d).first, (*d).count),
        null_mut(),
    );
}
pub unsafe fn XStringToKeysym(s: *const c_char) -> W {
    keysym(CStr::from_ptr(s).to_bytes())
}
fn keysym(name: &[u8]) -> W {
    if name.len() == 1 && name[0].is_ascii_alphanumeric() {
        return name[0] as W;
    }
    match name {
        b"space" => 0x20,
        b"equal" => 0x3d,
        b"minus" => 0x2d,
        b"Tab" => 0xff09,
        b"Return" => 0xff0d,
        b"Escape" => 0xff1b,
        b"Home" => 0xff50,
        b"Left" => 0xff51,
        b"Up" => 0xff52,
        b"Right" => 0xff53,
        b"Down" => 0xff54,
        _ => return lookup_keysym(name),
    }
}
#[cold]
#[inline(never)]
fn lookup_keysym(name: &[u8]) -> W {
    let table = include_bytes!("keysyms.txt");
    let (mut lo, mut hi) = (0, table.len());
    while lo < hi {
        let mut mid = (lo + hi) / 2;
        while mid > lo && table[mid - 1] != b'\n' {
            mid -= 1;
        }
        let end = mid
            + table[mid..hi]
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(hi - mid);
        let row = &table[mid..end];
        let sep = row.iter().position(|&b| b == b' ').unwrap();
        match name.cmp(&row[..sep]) {
            std::cmp::Ordering::Less => hi = mid,
            std::cmp::Ordering::Greater => lo = end + 1,
            std::cmp::Ordering::Equal => {
                return u32::from_str_radix(std::str::from_utf8(&row[sep + 1..]).unwrap(), 16)
                    .unwrap() as W
            }
        }
    }
    let s = std::str::from_utf8(name).unwrap_or("");
    if let Some(u) = s
        .strip_prefix('U')
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .filter(|&u| u >= 0x20 && u <= 0x10ffff && !(0xd800..=0xdfff).contains(&u))
    {
        return if u <= 0xff {
            u as W
        } else {
            (0x01000000 | u) as W
        };
    }
    s.strip_prefix("0x")
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .unwrap_or(0) as W
}
pub unsafe fn XKeysymToKeycode(d: D, s: W) -> u8 {
    let p = (*d).keymap;
    if p.is_null() || s == 0 {
        return 0;
    }
    let n = *p.add(1) as usize;
    for col in 0..n {
        for row in 0..(*d).count as usize {
            if wid(p, 32 + (row * n + col) * 4) == s {
                return (*d).first + row as u8;
            }
        }
    }
    0
}
pub unsafe fn XGrabKey(d: D, k: i32, m: u32, w: W, owner: i32, p: i32, b: i32) {
    xcb_grab_key(
        (*d).raw,
        owner as u8,
        w as u32,
        m as u16,
        k as u8,
        p as u8,
        b as u8,
    );
}
pub unsafe fn XUngrabKey(d: D, k: i32, m: u32, w: W) {
    xcb_ungrab_key((*d).raw, k as u8, w as u32, m as u16);
}
pub unsafe fn XGrabButton(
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
) {
    xcb_grab_button(
        (*d).raw,
        owner as u8,
        w as u32,
        mask as u16,
        p as u8,
        b as u8,
        confine as u32,
        cursor as u32,
        k as u8,
        m as u16,
    );
}
pub unsafe fn XUngrabButton(d: D, k: u32, m: u32, w: W) {
    xcb_ungrab_button((*d).raw, k as u8, w as u32, m as u16);
}
pub unsafe fn XAllowEvents(d: D, mode: i32, time: W) {
    xcb_allow_events((*d).raw, mode as u8, time as u32);
    xcb_flush((*d).raw);
}
pub unsafe fn XInternAtom(d: D, name: *const c_char, only: i32) -> W {
    let c = (*d).raw;
    let s = CStr::from_ptr(name).to_bytes();
    let p = xcb_intern_atom_reply(
        c,
        xcb_intern_atom(c, only as u8, s.len() as u16, s.as_ptr()),
        null_mut(),
    );
    if p.is_null() {
        return 0;
    }
    let id = wid(p, 8);
    free(p.cast());
    id
}
pub unsafe fn XGetWindowProperty(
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
) -> i32 {
    let c = (*d).raw;
    let p = xcb_get_property_reply(
        c,
        xcb_get_property(
            c,
            delete as u8,
            w as u32,
            property as u32,
            typ as u32,
            offset as u32,
            length as u32,
        ),
        null_mut(),
    );
    if p.is_null() {
        return 1;
    }
    *actual = wid(p, 8);
    *format = *p.add(1) as i32;
    *remaining = wid(p, 12);
    *count = wid(p, 16);
    // All callers request protocol-format 32-bit atoms/windows.
    *data = if *format == 32 {
        copy_windows(p.add(32), *count as usize).cast()
    } else {
        null_mut()
    };
    free(p.cast());
    0
}
pub unsafe fn XGetTransientForHint(d: D, w: W, parent: *mut W) -> i32 {
    let (mut actual, mut format, mut count, mut remaining, mut data) = (0, 0, 0, 0, null_mut());
    let ok = XGetWindowProperty(
        d,
        w,
        68,
        0,
        1,
        0,
        33,
        &mut actual,
        &mut format,
        &mut count,
        &mut remaining,
        &mut data,
    ) == 0
        && actual == 33
        && format == 32
        && count > 0
        && !data.is_null();
    if ok {
        *parent = *data.cast::<W>();
    }
    free(data.cast());
    ok as i32
}
pub unsafe fn XGetWMProtocols(d: D, w: W, list: *mut *mut W, n: *mut i32) -> i32 {
    let atom = XInternAtom(d, b"WM_PROTOCOLS\0".as_ptr().cast(), 0);
    let (mut actual, mut format, mut count, mut remaining, mut data) = (0, 0, 0, 0, null_mut());
    let ok = XGetWindowProperty(
        d,
        w,
        atom,
        0,
        1024,
        0,
        4,
        &mut actual,
        &mut format,
        &mut count,
        &mut remaining,
        &mut data,
    ) == 0
        && actual == 4
        && format == 32;
    *list = data.cast();
    *n = count as i32;
    ok as i32
}
fn put16(b: &mut [u8], offset: usize, v: u16) {
    b[offset..offset + 2].copy_from_slice(&v.to_ne_bytes());
}
fn put32(b: &mut [u8], offset: usize, v: u32) {
    b[offset..offset + 4].copy_from_slice(&v.to_ne_bytes());
}
pub unsafe fn XSendEvent(d: D, w: W, propagate: i32, mask: L, event: *mut Event) {
    let m = &*(event.cast::<Message>());
    let mut b = [0u8; 32];
    b[0] = 33;
    b[1] = m.format as u8;
    put32(&mut b, 4, m.head.window as u32);
    put32(&mut b, 8, m.atom as u32);
    for i in 0..5 {
        put32(&mut b, 12 + i * 4, m.data[i] as u32);
    }
    xcb_send_event((*d).raw, propagate as u8, w as u32, mask as u32, b.as_ptr());
}
pub unsafe fn notify_geometry(d: D, id: W, rect: crate::layout::Rect, border: i64) {
    let mut b = [0u8; 32];
    b[0] = 22;
    put32(&mut b, 4, id as u32);
    put32(&mut b, 8, id as u32);
    for (offset, value) in [
        (16, rect.x),
        (18, rect.y),
        (20, rect.w),
        (22, rect.h),
        (24, border),
    ] {
        put16(&mut b, offset, value as u16);
    }
    xcb_send_event((*d).raw, 0, id as u32, 1 << 17, b.as_ptr());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_named_keysyms() {
        for row in include_str!("keysyms.txt").lines() {
            let (name, value) = row.split_once(' ').unwrap();
            assert_eq!(
                keysym(name.as_bytes()),
                u32::from_str_radix(value, 16).unwrap() as W,
                "{name}"
            );
        }
        assert_eq!(keysym(b"U20AC"), 0x010020ac);
        assert_eq!(keysym(b"NotAKeysym"), 0);
    }
}
