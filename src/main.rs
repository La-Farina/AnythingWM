mod config;
mod desktop;
mod identity;
mod layout;
mod x;
use config::Config;
use layout::{round_i64, Rect};
use std::{
    ffi::CString,
    io::{ErrorKind, Read},
    mem::zeroed,
    os::fd::AsRawFd,
    os::unix::process::CommandExt,
    process::{Child, ChildStdout, Command, Stdio},
    ptr::null_mut,
    time::{Duration, Instant},
};
use x::*;
const LOCKS: [u32; 4] = [0, 2, 16, 18];
const MODES: [&str; 4] = ["canva", "float", "dynamic", "mono"];
struct Client {
    id: W,
    canvas: Rect,
    float: Rect,
    original: i32,
    last: Option<(Rect, i64, bool, u64)>,
    workspace: usize,
    mapped: bool,
    ignored_unmaps: usize,
    fixed_canvas: bool,
}
#[derive(Clone, Copy)]
struct Drag {
    button: u32,
    x: i64,
    y: i64,
    id: W,
    start: Rect,
    cam: (i64, i64),
    shift: bool,
}
struct Selection {
    rect: Option<Rect>,
    child: Child,
    stdout: Option<ChildStdout>,
    output: Vec<u8>,
}
#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}
extern "C" {
    fn poll(fds: *mut PollFd, n: usize, timeout: i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}
impl Selection {
    fn cancel(&mut self) {
        self.rect = None;
        // Terminate the whole chooser pipeline, not just its shell.
        unsafe {
            kill(-(self.child.id() as i32), 9);
        }
    }
    fn read(&mut self) {
        let mut buf = [0u8; 4096];
        if let Some(out) = self.stdout.as_mut() {
            loop {
                match out.read(&mut buf) {
                    Ok(0) => {
                        self.stdout = None;
                        break;
                    }
                    Ok(n) if self.output.len() + n <= 65536 => {
                        self.output.extend_from_slice(&buf[..n])
                    }
                    Ok(_) => {
                        self.cancel();
                        self.stdout = None;
                        break;
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        self.cancel();
                        self.stdout = None;
                        break;
                    }
                }
            }
        }
    }
}
struct Wm {
    d: D,
    root: W,
    pointer_cursor: W,
    screen: Rect,
    c: Config,
    keys: Vec<(u32, u32, String)>,
    clients: Vec<Client>,
    focus: usize,
    cam: (i64, i64),
    zoom: f64,
    drag: Option<Drag>,
    fullscreen: Option<W>,
    workspace: usize,
    desk: desktop::Desktop,
    workspace_focus: [W; desktop::MAX * 9],
    outline: [W; 4],
    selection: Option<Selection>,
    pending: Option<(Rect, Instant, usize)>,
    window_type_atom: W,
    normal_type_atom: W,
}
unsafe fn attrs(d: D, id: W) -> Option<Attr> {
    let mut a = zeroed();
    (XGetWindowAttributes(d, id, &mut a) != 0).then_some(a)
}
unsafe fn atom(d: D, s: &str) -> W {
    XInternAtom(d, CString::new(s).unwrap().as_ptr(), 0)
}
fn workspace_action(a: &str) -> bool {
    a.starts_with("workspace_") || a.starts_with("send_")
}
unsafe fn workspace_grabs(d: D, root: W, keys: &[(u32, u32, String)], enabled: bool) {
    for (k, m, a) in keys {
        if !workspace_action(a) {
            continue;
        }
        for lock in LOCKS {
            if enabled {
                XGrabKey(d, *k as i32, *m | lock, root, 0, 1, 1);
            } else {
                XUngrabKey(d, *k as i32, *m | lock, root);
            }
        }
    }
}
unsafe fn bind(d: D, root: W, cursor: W, c: &Config) -> Result<Vec<(u32, u32, String)>, String> {
    refresh_keys(d);
    let mut keys = vec![];
    for (name, action) in &c.bindings {
        let mut m = if name.starts_with('!') { 0 } else { c.modifier };
        let mut parts = name.trim_start_matches('!').split('+');
        let sym = parts.next_back().unwrap();
        for p in parts {
            m |= match p {
                "Shift" => 1,
                "Ctrl" => 4,
                "Alt" => 8,
                "Super" => 64,
                _ => return Err(name.clone()),
            }
        }
        let k = XKeysymToKeycode(
            d,
            XStringToKeysym(CString::new(sym).map_err(|_| name.clone())?.as_ptr()),
        ) as u32;
        if k == 0 || keys.iter().any(|(a, b, _)| *a == k && *b == m) {
            return Err(format!("invalid or duplicate key {name}"));
        }
        keys.push((k, m, action.clone()))
    }
    XUngrabKey(d, 0, 32768, root);
    XUngrabButton(d, 0, 32768, root);
    for lock in LOCKS {
        for (k, m, a) in &keys {
            if workspace_action(a) && c.mode != "dynamic" {
                continue;
            }
            XGrabKey(d, *k as i32, *m | lock, root, 0, 1, 1);
        }
        for b in 1..=5 {
            // Use one stable cursor for WM gestures, even while windows move under it.
            XGrabButton(
                d,
                b,
                c.modifier | lock,
                root,
                0,
                4 | 8 | 64,
                1,
                1,
                0,
                cursor,
            );
            XGrabButton(
                d,
                b,
                c.modifier | 1 | lock,
                root,
                0,
                4 | 8 | 64,
                1,
                1,
                0,
                cursor,
            );
        }
    }
    Ok(keys)
}
impl Wm {
    unsafe fn region_candidate(&self, id: W) -> bool {
        let mut transient = 0;
        if XGetTransientForHint(self.d, id, &mut transient) != 0 {
            return false;
        }
        let (mut actual, mut format, mut count, mut remaining, mut data) = (0, 0, 0, 0, null_mut());
        let ok = XGetWindowProperty(
            self.d,
            id,
            self.window_type_atom,
            0,
            16,
            0,
            4,
            &mut actual,
            &mut format,
            &mut count,
            &mut remaining,
            &mut data,
        ) == 0;
        let normal = if ok && format == 32 && actual == 4 && count > 0 && !data.is_null() {
            std::slice::from_raw_parts(data.cast::<W>(), count as usize)
                .contains(&self.normal_type_atom)
        } else {
            true
        };
        if !data.is_null() {
            XFree(data.cast());
        }
        normal
    }
    fn visible(&self, v: &Client) -> bool {
        self.c.mode != "dynamic" || v.workspace == self.workspace
    }
    fn visible_indices(&self) -> Vec<usize> {
        self.clients
            .iter()
            .enumerate()
            .filter_map(|(i, v)| self.visible(v).then_some(i))
            .collect()
    }
    fn current(&self) -> W {
        self.clients
            .get(self.focus)
            .filter(|c| self.visible(c))
            .map_or(0, |c| c.id)
    }
    fn remember_focus(&mut self) {
        if self.c.mode == "dynamic" && self.current() != 0 {
            self.workspace_focus[self.workspace] = self.current();
        }
    }
    fn restore_focus(&mut self) {
        let saved = self.workspace_focus[self.workspace];
        self.focus = self
            .clients
            .iter()
            .position(|v| v.id == saved && self.visible(v))
            .or_else(|| self.clients.iter().rposition(|v| self.visible(v)))
            .unwrap_or(usize::MAX);
    }
    unsafe fn outline_clear(&mut self) {
        for w in &mut self.outline {
            if *w != 0 {
                XDestroyWindow(self.d, *w);
                *w = 0;
            }
        }
    }
    unsafe fn outline_show(&mut self, r: Rect) {
        let t = 2.min(r.w).min(r.h);
        let edges = [
            (r.x, r.y, r.w, t),
            (r.x, r.y + r.h - t, r.w, t),
            (r.x, r.y, t, r.h),
            (r.x + r.w - t, r.y, t, r.h),
        ];
        for (i, (x, y, w, h)) in edges.into_iter().enumerate() {
            if self.outline[i] == 0 {
                let win = XCreateSimpleWindow(
                    self.d,
                    self.root,
                    x as i32,
                    y as i32,
                    w as u32,
                    h as u32,
                    0,
                    0,
                    self.c.canvas_outline as W,
                );
                let mut a: SetAttr = zeroed();
                a.override_redirect = 1;
                XChangeWindowAttributes(self.d, win, 1 << 9, &mut a);
                self.outline[i] = win;
            } else {
                XMoveResizeWindow(
                    self.d,
                    self.outline[i],
                    x as i32,
                    y as i32,
                    w as u32,
                    h as u32,
                );
            }
            XMapRaised(self.d, self.outline[i]);
        }
    }
    fn drop_target(&self, source: W, x: i64, y: i64) -> Option<(usize, Rect)> {
        self.clients.iter().enumerate().find_map(|(i, v)| {
            if v.id == source || !self.visible(v) {
                return None;
            }
            let (mut r, b, _, _) = v.last?;
            r.w += 2 * b;
            r.h += 2 * b;
            (x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).then_some((i, r))
        })
    }
    fn drag_rect(d: Drag, x: i64, y: i64) -> Rect {
        Rect {
            x: d.x.min(x),
            y: d.y.min(y),
            w: (x - d.x).abs().max(1),
            h: (y - d.y).abs().max(1),
        }
    }
    unsafe fn select_region(&mut self, rect: Rect) {
        self.pending = None;
        // Child output is integrated into the X event loop. No thread,
        // auxiliary X connection or periodic wakeups when idle.
        match Command::new("sh")
            .args(["-c", &self.c.region_launcher])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
        {
            Ok(mut child) => {
                let stdout = child.stdout.take().unwrap();
                let fd = stdout.as_raw_fd();
                // Linux F_GETFL, F_SETFL and O_NONBLOCK.
                let flags = fcntl(fd, 3);
                if flags < 0 || fcntl(fd, 4, flags | 2048) < 0 {
                    kill(-(child.id() as i32), 9);
                    let _ = child.wait();
                    return;
                }
                self.selection = Some(Selection {
                    rect: Some(rect),
                    child,
                    stdout: Some(stdout),
                    output: Vec::new(),
                });
            }
            Err(e) => eprintln!("Region launcher: {e}"),
        }
    }
    fn cancel_selection(&mut self) {
        if let Some(s) = self.selection.as_mut() {
            s.cancel();
        }
    }
    fn menu_ready(&mut self) {
        let Some(s) = self.selection.as_mut() else {
            return;
        };
        s.read();
        let status = match s.child.try_wait() {
            Ok(Some(status)) => status,
            Ok(None) => return,
            Err(_) => {
                self.selection = None;
                return;
            }
        };
        if s.stdout.is_some() {
            return;
        }
        let s = self.selection.take().unwrap();
        if !status.success() || self.c.mode != "canva" {
            return;
        }
        if let (Some(rect), Ok(cmd)) = (s.rect, std::str::from_utf8(&s.output)) {
            let cmd = cmd.trim();
            if !cmd.is_empty() && !cmd.contains(['\n', '\0']) {
                self.pending = Some((
                    rect,
                    Instant::now() + Duration::from_secs(20),
                    self.workspace,
                ));
                self.launch(cmd);
            }
        }
    }
    unsafe fn next_event(&mut self, e: &mut Event) {
        while self.selection.is_some() {
            self.menu_ready();
            if XPending(self.d) > 0 || self.selection.is_none() {
                break;
            }
            let s = self.selection.as_ref().unwrap();
            let fd = s.stdout.as_ref().map_or(-1, |o| o.as_raw_fd());
            let mut fds = [
                PollFd {
                    fd: XConnectionNumber(self.d),
                    events: 1,
                    revents: 0,
                },
                PollFd {
                    fd,
                    events: 1,
                    revents: 0,
                },
            ];
            // Normally wait indefinitely for X input or pipe output/EOF.
            // A closed pipe can precede child exit, so briefly check only then.
            poll(fds.as_mut_ptr(), fds.len(), if fd < 0 { 50 } else { -1 });
        }
        XNextEvent(self.d, e);
    }
    fn launch(&self, cmd: &str) {
        if let Err(e) = Command::new("sh")
            .args(["-c", r#"sh -c "$1" &"#, "anythingwm", cmd])
            .status()
        {
            eprintln!("{e}")
        }
    }
    fn reveal(&mut self) {
        if self.c.mode == "canva" && self.current() != 0 {
            let r = self.clients[self.focus].canvas;
            let (x, y) = self.cam;
            let viewport = self.screen.screen_to_canvas(self.cam, self.zoom);
            if r.x < x || r.x + r.w > x + viewport.w || r.y < y || r.y + r.h > y + viewport.h {
                self.cam = (r.x - (viewport.w - r.w) / 2, r.y - (viewport.h - r.h) / 2)
            }
        }
    }
    unsafe fn manage(&mut self, id: W, existing: bool) {
        let Some(a) = attrs(self.d, id) else { return };
        if a.redirect != 0 || a.class != 1 || existing && a.state != 2 {
            return;
        }
        if !self.clients.iter().any(|v| v.id == id) {
            let offset = 24 * (self.clients.len() % 7) as i64;
            let w = (a.w as i64).min(self.screen.w);
            let h = (a.h as i64).min(self.screen.h);
            let float = if existing {
                Rect {
                    x: a.x as i64,
                    y: a.y as i64,
                    w,
                    h,
                }
            } else {
                Rect {
                    x: ((self.screen.w - w) / 2 + offset).min(self.screen.w - w),
                    y: ((self.screen.h - h) / 2 + offset).min(self.screen.h - h),
                    w,
                    h,
                }
            };
            let mut canvas = float.screen_to_canvas(self.cam, self.zoom);
            let mut workspace = self.workspace;
            let mut fixed_canvas = false;
            if self
                .pending
                .is_some_and(|(_, until, _)| Instant::now() >= until)
            {
                self.pending = None;
            }
            if self.pending.is_some() && !existing && self.region_candidate(id) {
                if let Some((r, _, ws)) = self.pending.take() {
                    canvas = r;
                    workspace = ws;
                    fixed_canvas = true;
                }
            }
            self.focus = self.clients.len();
            self.clients.push(Client {
                id,
                float,
                canvas,
                original: a.border,
                last: None,
                workspace,
                mapped: existing,
                ignored_unmaps: 0,
                fixed_canvas,
            });
            self.fullscreen = None;
        }
    }
    unsafe fn draw(&mut self, focus: bool) {
        if self.current() == 0 {
            self.restore_focus();
        }
        self.remember_focus();
        let c = &self.c;
        let tiled = self.desk.placements(
            c,
            self.screen,
            self.clients
                .iter()
                .map(|v| (v.workspace, v.id == self.workspace_focus[v.workspace])),
        );
        for (i, v) in self.clients.iter_mut().enumerate() {
            if c.mode == "dynamic" && (!self.desk.shown(v.workspace) || tiled[i].w == 0) {
                if v.mapped {
                    XUnmapWindow(self.d, v.id);
                    v.mapped = false;
                    v.ignored_unmaps += 1;
                    v.last = None;
                }
                continue;
            }
            let active = i == self.focus;
            let full = self.fullscreen == Some(v.id) || c.mode == "mono";
            let mut r = if full {
                if c.mode == "dynamic" {
                    self.desk.area(v.workspace, self.screen)
                } else {
                    self.screen
                }
            } else {
                match c.mode.as_str() {
                    "canva" => v.canvas.canvas_to_screen(self.cam, self.zoom),
                    "float" => v.float,
                    _ => tiled[i],
                }
            };

            let border = if full {
                0
            } else {
                c.border.min((r.w - 1) / 2).min((r.h - 1) / 2)
            };
            r.w -= 2 * border;
            r.h -= 2 * border;
            r = r.screen();
            let color = if active { c.active } else { c.inactive };
            let state = Some((r, border, active, color));
            if v.last == state {
                if !v.mapped {
                    XMapWindow(self.d, v.id);
                    v.mapped = true;
                }
                continue;
            }
            if v.last.map(|t| t.2) != Some(active) {
                XUngrabButton(self.d, 0, 32768, v.id);
                if !active {
                    for lock in LOCKS {
                        XGrabButton(self.d, 1, lock, v.id, 0, 4, 0, 1, 0, 0);
                    }
                }
            }
            if v.last.map(|t| t.1) != Some(border) {
                XSetWindowBorderWidth(self.d, v.id, border as u32);
            }
            XSetWindowBorder(self.d, v.id, color as W);
            if v.last.map(|t| t.0) != Some(r) {
                XMoveResizeWindow(self.d, v.id, r.x as i32, r.y as i32, r.w as u32, r.h as u32);
            }
            v.last = state;
            if !v.mapped {
                XMapWindow(self.d, v.id);
                v.mapped = true;
            }
        }
        if focus && self.current() != 0 {
            XRaiseWindow(self.d, self.current());
            XSetInputFocus(self.d, self.current(), 1, 0);
        } else if focus {
            XSetInputFocus(self.d, 1, 1, 0);
        }
    }
    unsafe fn close(&self) {
        let w = self.current();
        if w == 0 {
            return;
        }
        let delete = atom(self.d, "WM_DELETE_WINDOW");
        let mut list = null_mut();
        let mut n = 0;
        if XGetWMProtocols(self.d, w, &mut list, &mut n) != 0 && !list.is_null() {
            let supported = std::slice::from_raw_parts(list, n as usize).contains(&delete);
            XFree(list.cast());
            if supported {
                let mut e = Event { raw: [0; 24] };
                let msg = &mut *(&mut e as *mut Event as *mut Message);
                msg.head.kind = 33;
                msg.head.window = w;
                msg.format = 32;
                msg.atom = atom(self.d, "WM_PROTOCOLS");
                msg.data[0] = delete as L;
                XSendEvent(self.d, w, 0, 0, &mut e);
                return;
            }
        }
        eprintln!("Client does not support WM_DELETE_WINDOW")
    }
    unsafe fn action(&mut self, a: &str) -> bool {
        let visible = self.visible_indices();
        let n = visible.len();
        let step = round_i64(self.c.step as f64 / self.zoom);
        if a == "save_session" {
            self.desk
                .save("x11", &self.c, self.cam, self.zoom, self.workspace);
            return true;
        }
        if a == "quit" {
            return false;
        }
        if a == "close" {
            self.close();
            return true;
        }
        if a == "terminal" || a == "launcher" || a.starts_with("exec ") {
            self.pending = None;
            let cmd = match a {
                "terminal" => &self.c.terminal,
                "launcher" => &self.c.launcher,
                _ => &a[5..],
            };
            self.launch(cmd);
            return true;
        }
        self.remember_focus();
        self.drag = None;
        self.outline_clear();
        let old_mode = self.c.mode.clone();
        if a == "cancel" {
            self.pending = None;
            self.cancel_selection();
            return true;
        }
        if matches!(
            a,
            "monitor_next" | "monitor_prev" | "move_monitor_next" | "move_monitor_prev"
        ) {
            if self.c.mode != "dynamic" || self.desk.count() == 1 {
                return true;
            }
            let n = self.desk.count();
            let dst = self.desk.selected
                [(self.workspace / 9 + if a.ends_with("next") { 1 } else { n - 1 }) % n];
            if a.starts_with("move_") {
                if self.focus >= self.clients.len() {
                    return true;
                }
                self.workspace_focus[dst] = self.current();
                self.clients[self.focus].workspace = dst;
            } else {
                self.workspace = dst;
            }
            self.restore_focus();
            self.fullscreen = None;
            self.draw(true);
            return true;
        }
        if let Some((send, ws)) = a
            .strip_prefix("workspace_")
            .map(|s| (false, s))
            .or_else(|| a.strip_prefix("send_").map(|s| (true, s)))
        {
            if self.c.mode != "dynamic" {
                return true;
            }
            let Ok(ws) = ws.parse::<usize>() else {
                return true;
            };
            if !(1..=9).contains(&ws) {
                return true;
            }
            let ws = self.workspace / 9 * 9 + ws - 1;
            if ws == self.workspace {
                return true;
            }
            if send {
                if self.current() == 0 {
                    return true;
                }
                self.workspace_focus[ws] = self.current();
                self.clients[self.focus].workspace = ws;
            } else {
                self.workspace = ws;
                self.desk.selected[ws / 9] = ws;
            }
            self.restore_focus();
            self.fullscreen = None;
            self.draw(true);
            return true;
        }
        match a {
            "reload" => match config::load().and_then(|mut c| {
                c.mode = self.c.mode.clone();
                c.layout = self.c.layout.clone();
                bind(self.d, self.root, self.pointer_cursor, &c).map(|keys| (c, keys))
            }) {
                Ok((mut c, k)) => {
                    c.mode = self.c.mode.clone();
                    c.layout = self.c.layout.clone();
                    self.c = c;
                    self.keys = k
                }
                Err(e) => {
                    eprintln!("Config rejected: {e}");
                    return true;
                }
            },
            "cycle" => {
                self.c.mode =
                    MODES[(MODES.iter().position(|v| *v == self.c.mode).unwrap() + 1) % 4].into()
            }
            "canva" | "float" | "dynamic" | "mono" => self.c.mode = a.into(),
            "niri" | "hypr" | "dwm" => {
                self.c.layout = a.into();
                self.c.mode = "dynamic".into()
            }
            "next" | "prev" | "swap_next" | "swap_prev" if n > 0 => {
                let at = visible.iter().position(|i| *i == self.focus).unwrap_or(0);
                let next = visible[(at + if a.ends_with("next") { 1 } else { n - 1 }) % n];
                if a.starts_with("swap") {
                    self.clients.swap(next, self.focus)
                }
                self.focus = next;
                self.reveal();
            }
            "grow" | "shrink" => {
                self.c.ratio = (self.c.ratio + if a == "grow" { 5 } else { -5 }).clamp(20, 90)
            }
            "zoom_in" | "zoom_out" | "zoom_reset" if self.c.mode == "canva" => {
                let (mut root, mut child, mut rx, mut ry, mut x, mut y, mut mask) =
                    (0, 0, 0, 0, 0, 0, 0);
                if XQueryPointer(
                    self.d, self.root, &mut root, &mut child, &mut rx, &mut ry, &mut x, &mut y,
                    &mut mask,
                ) == 0
                {
                    rx = (self.screen.w / 2) as i32;
                    ry = (self.screen.h / 2) as i32;
                }
                self.adjust_zoom(a, rx.into(), ry.into());
                return true;
            }
            "left" | "right" | "up" | "down" | "origin" if self.c.mode == "canva" => match a {
                "left" => self.cam.0 -= step,
                "right" => self.cam.0 += step,
                "up" => self.cam.1 -= step,
                "down" => self.cam.1 += step,
                _ => self.cam = (0, 0),
            },
            _ => return true,
        }
        if self.c.mode != old_mode {
            workspace_grabs(self.d, self.root, &self.keys, self.c.mode == "dynamic");
            self.pending = None;
            self.cancel_selection();
            if self.c.mode == "dynamic" {
                self.restore_focus();
            }
        }
        self.fullscreen = None;
        self.draw(true);
        true
    }
    unsafe fn press(&mut self, e: &Input) {
        let modified = e.head.window == self.root;
        let id = if modified { e.sub } else { e.head.window };
        let shift = e.state & 1 != 0;
        if modified && (e.key == 4 || e.key == 5) {
            if self.c.mode == "canva" && self.drag.is_none() {
                self.adjust_zoom(
                    if e.key == 4 { "zoom_in" } else { "zoom_out" },
                    e.rx.into(),
                    e.ry.into(),
                );
            }
            return;
        }
        if modified && self.c.mode == "canva" && (!shift || e.key == 2) {
            if e.key == 3 && self.selection.is_some() {
                return;
            }
            self.drag = Some(Drag {
                button: e.key,
                x: e.rx.into(),
                y: e.ry.into(),
                id: 0,
                start: self.screen,
                cam: self.cam,
                shift,
            });
            return;
        }
        if self.c.mode == "dynamic" {
            if let Some(ws) = self
                .clients
                .iter()
                .find(|v| v.id == id && self.desk.shown(v.workspace))
                .map(|v| v.workspace)
            {
                if ws != self.workspace {
                    self.remember_focus();
                    self.workspace = ws;
                    self.restore_focus();
                    self.fullscreen = None;
                }
            }
        }
        if let Some(i) = self
            .clients
            .iter()
            .position(|v| v.id == id && self.visible(v))
        {
            if modified
                && !shift
                && e.key == 1
                && self.fullscreen.is_none()
                && self.c.mode == "dynamic"
            {
                self.drag = Some(Drag {
                    button: 1,
                    id,
                    start: self.screen,
                    cam: self.cam,
                    x: e.rx.into(),
                    y: e.ry.into(),
                    shift,
                });
                return;
            }
            if i != self.focus {
                self.fullscreen = None
            }
            self.focus = i;
            self.draw(true);
            if modified
                && self.fullscreen.is_none()
                && matches!(self.c.mode.as_str(), "float" | "canva")
                && e.key != 2
            {
                let v = &self.clients[i];
                self.drag = Some(Drag {
                    button: e.key,
                    x: e.rx.into(),
                    y: e.ry.into(),
                    id,
                    start: if self.c.mode == "float" {
                        v.float
                    } else {
                        v.canvas
                    },
                    cam: self.cam,
                    shift,
                });
            }
        }
        if !modified {
            // The ordinary click-to-focus grab uses GrabModeSync for the
            // pointer. ReplayPointer releases it and delivers the click to
            // the newly focused app. ReplayKeyboard would leave it frozen.
            XAllowEvents(self.d, REPLAY_POINTER, 0);
        }
    }
    unsafe fn motion(&mut self, e: &Input) {
        let Some(d) = self.drag else { return };
        if self.c.mode == "dynamic" {
            let target = self.drop_target(d.id, e.rx.into(), e.ry.into());
            if let Some((_, r)) = target {
                self.outline_show(r)
            } else {
                self.outline_clear()
            }
            return;
        }
        let zoom = if self.c.mode == "canva" {
            self.zoom
        } else {
            1.0
        };
        let dx = round_i64((e.rx as i64 - d.x) as f64 / zoom);
        let dy = round_i64((e.ry as i64 - d.y) as f64 / zoom);
        if d.id == 0 && d.button == 3 && !d.shift {
            self.outline_show(Self::drag_rect(d, e.rx.into(), e.ry.into()));
            return;
        }
        if d.id == 0 {
            self.cam = (d.cam.0 - dx, d.cam.1 - dy)
        } else if let Some(v) = self.clients.iter_mut().find(|v| v.id == d.id) {
            let mut r = d.start;
            if d.button == 1 {
                r = r.shift(dx, dy)
            } else {
                r.w = (r.w + dx).clamp(64, 30000);
                r.h = (r.h + dy).clamp(48, 30000)
            }
            if self.c.mode == "float" {
                r.x = r.x.clamp(1 - r.w, self.screen.w - 1);
                r.y = r.y.clamp(1 - r.h, self.screen.h - 1);
                v.float = r
            } else {
                v.fixed_canvas = true;
                v.canvas = r
            }
        }
        self.draw(false)
    }
    unsafe fn release(&mut self, e: &Input) {
        let Some(d) = self.drag else {
            return;
        };
        if e.key != d.button {
            return;
        }
        if self.c.mode == "dynamic" {
            let (x, y) = (i64::from(e.rx), i64::from(e.ry));
            self.drag = None;
            self.outline_clear();
            if let Some(from) = self
                .clients
                .iter()
                .position(|v| v.id == d.id && self.visible(v))
            {
                let to = if (x - d.x).abs().max((y - d.y).abs()) >= 4 {
                    self.drop_target(d.id, x, y).map(|p| p.0)
                } else {
                    None
                };
                if let Some(i) = to {
                    self.clients.swap(from, i);
                    self.focus = i;
                    self.draw(true);
                } else if (x - d.x).abs().max((y - d.y).abs()) < 4 {
                    self.focus = from;
                    self.draw(true);
                }
            }
            return;
        }
        self.motion(e);
        self.drag = None;
        self.outline_clear();
        if self.c.mode == "canva" && d.id == 0 && d.button == 3 && !d.shift {
            let r = Self::drag_rect(d, e.rx.into(), e.ry.into());
            if r.w >= 32 && r.h >= 32 {
                self.select_region(r.screen_to_canvas(d.cam, self.zoom));
            }
        }
    }
    unsafe fn adjust_zoom(&mut self, action: &str, x: i64, y: i64) {
        let factor = 1.0 + self.c.zoom_step as f64 / 100.0;
        let next = match action {
            "zoom_in" => self.zoom * factor,
            "zoom_out" => self.zoom / factor,
            _ => 1.0,
        }
        .clamp(0.1, 4.0);
        if next == self.zoom {
            return;
        }
        // Keep the world point beneath the pointer stationary.
        self.cam.0 += round_i64(x as f64 / self.zoom - x as f64 / next);
        self.cam.1 += round_i64(y as f64 / self.zoom - y as f64 / next);
        self.zoom = next;
        self.fullscreen = None;
        self.draw(false);
    }
    unsafe fn run(&mut self) {
        let mut root = 0;
        let mut parent = 0;
        let mut list = null_mut();
        let mut count = 0;
        if XQueryTree(
            self.d,
            self.root,
            &mut root,
            &mut parent,
            &mut list,
            &mut count,
        ) != 0
            && !list.is_null()
        {
            for &id in std::slice::from_raw_parts(list, count as usize) {
                self.manage(id, true)
            }
            XFree(list.cast());
        }
        self.draw(true);
        let state = atom(self.d, "_NET_WM_STATE");
        let fs = atom(self.d, "_NET_WM_STATE_FULLSCREEN");
        loop {
            let mut e = Event { raw: [0; 24] };
            self.next_event(&mut e);
            match e.kind {
                2 => {
                    let k = e.input();
                    if let Some((_, _, a)) = self
                        .keys
                        .iter()
                        .find(|(code, m, _)| *code == k.key && *m == k.state & !18)
                    {
                        if !self.action(&a.clone()) {
                            break;
                        }
                    }
                }
                4 => self.press(e.input()),
                5 => self.release(e.input()),
                6 => {
                    while XPending(self.d) > 0 {
                        let mut p = Event { raw: [0; 24] };
                        XPeekEvent(self.d, &mut p);
                        if p.kind != 6 {
                            break;
                        }
                        XNextEvent(self.d, &mut e);
                    }
                    self.motion(e.input())
                }
                17 | 18 => {
                    let id = e.request().window;
                    if let Some(i) = self.clients.iter().position(|v| v.id == id) {
                        if e.kind == 18 && self.clients[i].ignored_unmaps > 0 {
                            self.clients[i].ignored_unmaps -= 1;
                            continue;
                        }
                        let focused = self.current();
                        let old = self.clients.remove(i);
                        if e.kind == 18 {
                            XUngrabButton(self.d, 0, 32768, id);
                            XSetWindowBorderWidth(self.d, id, old.original as u32);
                        }
                        if self.fullscreen == Some(id) {
                            self.fullscreen = None
                        }
                        self.focus = self
                            .clients
                            .iter()
                            .position(|v| v.id == focused)
                            .unwrap_or(usize::MAX);
                        if self.current() == 0 {
                            XSetInputFocus(self.d, 1, 1, 0);
                        }
                        self.draw(true)
                    }
                }
                20 => {
                    self.manage(e.request().window, false);
                    self.draw(true)
                }
                22 => {
                    if e.request().window != self.root {
                        continue;
                    }
                    if let Some(a) = attrs(self.d, self.root) {
                        self.screen.w = a.w.into();
                        self.screen.h = a.h.into();
                        self.draw(false)
                    }
                }
                23 => {
                    let r = e.request();
                    if let Some(i) = self.clients.iter().position(|v| v.id == r.window) {
                        let before = self.clients[i].last;
                        if matches!(self.c.mode.as_str(), "float" | "canva")
                            && self.fullscreen != Some(r.window)
                            && !(self.c.mode == "canva"
                                && (self.clients[i].fixed_canvas || self.zoom != 1.0))
                        {
                            let v = &mut self.clients[i];
                            let rect = if self.c.mode == "float" {
                                &mut v.float
                            } else {
                                &mut v.canvas
                            };
                            if r.mask & 4 != 0 {
                                rect.w = (r.changes.w as i64 + 2 * self.c.border).clamp(1, 30000)
                            }
                            if r.mask & 8 != 0 {
                                rect.h = (r.changes.h as i64 + 2 * self.c.border).clamp(1, 30000)
                            }
                            self.draw(false)
                        }
                        if self.clients[i].last == before {
                            if let Some((rect, border, _, _)) = before {
                                notify_geometry(self.d, r.window, rect, border);
                            }
                        }
                    } else {
                        XConfigureWindow(self.d, r.window, r.mask as u32, &mut r.changes);
                    }
                }
                33 => {
                    let msg = e.message();
                    let id = msg.head.window;
                    if msg.atom == state
                        && msg.format == 32
                        && msg.data[1..3].contains(&(fs as L))
                        && id == self.current()
                    {
                        self.fullscreen = match msg.data[0] {
                            1 => Some(id),
                            2 if self.fullscreen.is_none() => Some(id),
                            _ => None,
                        };
                        self.draw(true)
                    }
                }
                _ => (),
            }
        }
        self.cancel_selection();
        if let Some(mut s) = self.selection.take() {
            let _ = s.child.try_wait();
        }
        self.outline_clear();
        for v in &self.clients {
            XSetWindowBorderWidth(self.d, v.id, v.original as u32);
            let r = v.float.screen();
            XMoveResizeWindow(self.d, v.id, r.x as i32, r.y as i32, r.w as u32, r.h as u32);
            if !v.mapped {
                XMapWindow(self.d, v.id);
            }
        }
    }
}
fn main() -> Result<(), String> {
    identity::set_name();
    match std::env::args().nth(1).as_deref() {
        Some("--version") => {
            println!("AnythingWM {} (X11)", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--defaults") => {
            print!("{}", config::DEFAULT);
            return Ok(());
        }
        Some("--check") => {
            config::load()?;
            println!("Config parsed. Keysyms are checked on X11 startup.");
            return Ok(());
        }
        Some(_) => {
            println!("xanythingwm [--defaults | --check | --version]");
            return Ok(());
        }
        None => (),
    }
    let c = config::load()?;
    unsafe {
        let d = XOpenDisplay(null_mut());
        if d.is_null() {
            return Err("Cannot open DISPLAY".into());
        }
        let root = XDefaultRootWindow(d);
        if !claim_root(d, root, (1 << 20) | (1 << 19) | (1 << 17)) {
            return Err("Another WM owns this display".into());
        }
        let a = attrs(d, root).ok_or("Cannot query root")?;
        // XC_left_ptr from the standard X11 cursor font.
        // Set it only after acquiring WM ownership. Apps keep their own cursors.
        let pointer_cursor = arrow_cursor(d);
        if pointer_cursor != 0 {
            XDefineCursor(d, root, pointer_cursor);
        } else {
            eprintln!("Could not allocate the default arrow cursor");
        }
        let keys = bind(d, root, pointer_cursor, &c)?;
        let mut wm = Wm {
            d,
            root,
            pointer_cursor,
            screen: Rect {
                x: 0,
                y: 0,
                w: a.w.into(),
                h: a.h.into(),
            },
            c,
            keys,
            clients: vec![],
            focus: 0,
            cam: (0, 0),
            zoom: 1.0,
            drag: None,
            fullscreen: None,
            workspace: 0,
            desk: desktop::Desktop::new()?,
            workspace_focus: [0; desktop::MAX * 9],
            outline: [0; 4],
            selection: None,
            pending: None,
            window_type_atom: atom(d, "_NET_WM_WINDOW_TYPE"),
            normal_type_atom: atom(d, "_NET_WM_WINDOW_TYPE_NORMAL"),
        };
        wm.desk.resume(
            "x11",
            &mut wm.c,
            &mut wm.cam,
            &mut wm.zoom,
            &mut wm.workspace,
        );
        workspace_grabs(d, root, &wm.keys, wm.c.mode == "dynamic");
        wm.run();
        wm.desk.save("x11", &wm.c, wm.cam, wm.zoom, wm.workspace);
        if pointer_cursor != 0 {
            XFreeCursor(d, pointer_cursor);
        }
        XCloseDisplay(d);
    }
    Ok(())
}
