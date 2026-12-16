mod config;
#[path = "../../src/desktop.rs"]
mod desktop;
#[path = "../../src/identity.rs"]
mod identity;
#[path = "../../src/layout.rs"]
mod layout;
use config::Config;
use layout::{round_i64 as round, Rect};
use std::{
    ffi::{c_char, c_void, CString},
    io::{ErrorKind, Read},
    os::{
        fd::AsRawFd,
        unix::{fs::PermissionsExt, process::CommandExt},
    },
    process::{Child, ChildStdout, Command, Stdio},
    ptr::null_mut,
    time::{Duration, Instant},
};
type Handle = *mut c_void;
const MODES: [&str; 4] = ["canva", "float", "dynamic", "mono"];
const LOCKS: u32 = 2 | 16;
extern "C" {
    fn wp_create(p: Handle, inherited_fd: i32) -> Handle;
    fn wp_run(s: Handle) -> i32;
    fn wp_test_attach(s: Handle, fd: i32) -> bool;
    fn wp_destroy(s: Handle);
    fn wp_quit(s: Handle);
    fn wp_place(
        v: Handle,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        border: i32,
        color: u32,
        visible: bool,
        active: bool,
        full: bool,
        tiled: bool,
    );
    fn wp_focus(s: Handle, v: Handle);
    fn wp_close(v: Handle);
    fn wp_outline(s: Handle, x: i32, y: i32, w: i32, h: i32, color: u32);
    fn wp_background(s: Handle, color: u32);
    fn wp_menu_timer(s: Handle, ms: i32);
    fn wp_keysym(name: *const c_char) -> u32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placement {
    rect: Rect,
    border: i64,
    color: u32,
    visible: bool,
    active: bool,
    full: bool,
    tiled: bool,
}
struct Client {
    id: Handle,
    canvas: Rect,
    float: Rect,
    workspace: usize,
    last: Option<Placement>,
}
#[derive(Clone, Copy)]
struct Drag {
    button: u32,
    x: i64,
    y: i64,
    id: Handle,
    start: Rect,
    cam: (i64, i64),
    edges: u32,
    region: bool,
}
struct Selection {
    child: Child,
    stdout: Option<ChildStdout>,
    output: Vec<u8>,
    rect: Option<Rect>,
}
impl Selection {
    fn cancel(&mut self) {
        self.rect = None;
        unsafe {
            kill(-(self.child.id() as i32), 9);
        }
    }
    fn read(&mut self) {
        if let Some(out) = self.stdout.as_mut() {
            let mut buf = [0; 4096];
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
struct Policy {
    server: Handle,
    c: Config,
    keys: Vec<(u32, u32, String)>,
    clients: Vec<Client>,
    focus: usize,
    screen: Rect,
    cam: (i64, i64),
    zoom: f64,
    pointer: (i64, i64),
    workspace: usize,
    desk: desktop::Desktop,
    workspace_focus: [Handle; desktop::MAX * 9],
    fullscreen: Handle,
    drag: Option<Drag>,
    selection: Option<Selection>,
    pending: Option<(Rect, Instant, usize)>,
}
fn keys(c: &Config) -> Result<Vec<(u32, u32, String)>, String> {
    let mut result = Vec::new();
    for (name, action) in &c.bindings {
        let mut mask = if name.starts_with('!') { 0 } else { c.modifier };
        let mut parts = name.trim_start_matches('!').split('+');
        let sym = parts.next_back().ok_or("empty binding")?;
        for part in parts {
            mask |= match part {
                "Shift" => 1,
                "Ctrl" => 4,
                "Alt" => 8,
                "Super" => 64,
                _ => return Err(format!("invalid modifier in {name}")),
            };
        }
        let key = unsafe { wp_keysym(CString::new(sym).map_err(|_| name.clone())?.as_ptr()) };
        if key == 0 || result.iter().any(|(k, m, _)| *k == key && *m == mask) {
            return Err(format!("invalid or duplicate binding {name}"));
        }
        result.push((key, mask, action.clone()));
    }
    Ok(result)
}
impl Policy {
    fn new(c: Config) -> Result<Self, String> {
        let keys = keys(&c)?;
        Ok(Self {
            server: null_mut(),
            c,
            keys,
            clients: vec![],
            focus: usize::MAX,
            screen: Rect {
                x: 0,
                y: 0,
                w: 1280,
                h: 720,
            },
            cam: (0, 0),
            zoom: 1.,
            pointer: (0, 0),
            workspace: 0,
            desk: desktop::Desktop::new()?,
            workspace_focus: [null_mut(); desktop::MAX * 9],
            fullscreen: null_mut(),
            drag: None,
            selection: None,
            pending: None,
        })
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
    fn current(&self) -> Handle {
        self.clients
            .get(self.focus)
            .filter(|v| self.visible(v))
            .map_or(null_mut(), |v| v.id)
    }
    fn remember(&mut self) {
        if self.c.mode == "dynamic" && !self.current().is_null() {
            self.workspace_focus[self.workspace] = self.current();
        }
    }
    fn restore(&mut self) {
        let saved = self.workspace_focus[self.workspace];
        self.focus = self
            .clients
            .iter()
            .position(|v| v.id == saved && self.visible(v))
            .or_else(|| self.clients.iter().rposition(|v| self.visible(v)))
            .unwrap_or(usize::MAX);
    }
    fn outline(&self, r: Option<Rect>) {
        if !self.server.is_null() {
            unsafe {
                let r = r.unwrap_or(Rect {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0,
                });
                wp_outline(
                    self.server,
                    r.x as i32,
                    r.y as i32,
                    r.w as i32,
                    r.h as i32,
                    self.c.canvas_outline as u32,
                );
            }
        }
    }
    fn clear_drag(&mut self) {
        self.drag = None;
        self.outline(None);
    }
    fn draw(&mut self, focus: bool) {
        if self.current().is_null() {
            self.restore();
        }
        self.remember();
        let c = &self.c;
        let tiled = self.desk.placements(
            c,
            self.screen,
            self.clients
                .iter()
                .map(|v| (v.workspace, v.id == self.workspace_focus[v.workspace])),
        );
        for (i, v) in self.clients.iter_mut().enumerate() {
            let shown = c.mode != "dynamic" || (self.desk.shown(v.workspace) && tiled[i].w > 0);
            let full = self.fullscreen == v.id || c.mode == "mono";
            let active = i == self.focus && shown;
            let mut r = if !shown {
                v.float
            } else if full {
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
                c.border.min((r.w - 1).max(0) / 2).min((r.h - 1).max(0) / 2)
            };
            r.w -= 2 * border;
            r.h -= 2 * border;
            r = r.screen();
            let color = if active { c.active } else { c.inactive } as u32;
            // Far-away Canva windows stay in world coordinates but are not rendered.
            let in_view = c.mode != "canva"
                || (r.x + r.w + 2 * border > 0
                    && r.y + r.h + 2 * border > 0
                    && r.x < self.screen.w
                    && r.y < self.screen.h);
            let state = Placement {
                rect: r,
                border,
                color,
                visible: shown && in_view,
                active,
                full,
                tiled: c.mode == "dynamic" && !full,
            };
            if v.last != Some(state) {
                v.last = Some(state);
                if !self.server.is_null() {
                    unsafe {
                        wp_place(
                            v.id,
                            r.x as i32,
                            r.y as i32,
                            r.w as i32,
                            r.h as i32,
                            border as i32,
                            color,
                            state.visible,
                            active,
                            full,
                            state.tiled,
                        )
                    }
                }
            }
        }
        if focus && !self.server.is_null() {
            unsafe { wp_focus(self.server, self.current()) }
        }
    }
    fn reveal(&mut self) {
        if self.c.mode != "canva" || self.current().is_null() {
            return;
        }
        let r = self.clients[self.focus].canvas;
        let view = self.screen.screen_to_canvas(self.cam, self.zoom);
        if r.x < view.x
            || r.y < view.y
            || r.x + r.w > view.x + view.w
            || r.y + r.h > view.y + view.h
        {
            self.cam = (r.x - (view.w - r.w) / 2, r.y - (view.h - r.h) / 2);
        }
    }
    fn map(&mut self, id: Handle, w: i64, h: i64, transient: bool) {
        if self.clients.iter().any(|v| v.id == id) {
            return;
        }
        let offset = 24 * (self.clients.len() % 7) as i64;
        let w = if w > 0 { w + 2 * self.c.border } else { 640 }.clamp(1, self.screen.w.max(1));
        let h = if h > 0 { h + 2 * self.c.border } else { 480 }.clamp(1, self.screen.h.max(1));
        let float = Rect {
            x: ((self.screen.w - w) / 2 + offset).min(self.screen.w - w),
            y: ((self.screen.h - h) / 2 + offset).min(self.screen.h - h),
            w,
            h,
        };
        let mut canvas = float.screen_to_canvas(self.cam, self.zoom);
        let mut workspace = self.workspace;
        if self.pending.is_some_and(|(_, t, _)| Instant::now() >= t) {
            self.pending = None;
        }
        if !transient && self.c.mode == "canva" {
            if let Some((r, _, ws)) = self.pending.take() {
                canvas = r;
                workspace = ws;
            }
        }
        self.focus = self.clients.len();
        self.clients.push(Client {
            id,
            canvas,
            float,
            workspace,
            last: None,
        });
        self.fullscreen = null_mut();
        self.draw(true);
    }
    fn unmap(&mut self, id: Handle) {
        if self.drag.is_some_and(|d| d.id == id) {
            self.clear_drag();
        }
        let focused = self.current();
        self.clients.retain(|v| v.id != id);
        for saved in &mut self.workspace_focus {
            if *saved == id {
                *saved = null_mut();
            }
        }
        if self.fullscreen == id {
            self.fullscreen = null_mut();
        }
        self.focus = self
            .clients
            .iter()
            .position(|v| v.id == focused)
            .unwrap_or(usize::MAX);
        self.draw(true);
    }
    fn launch(&self, cmd: &str) {
        if cmd.trim().is_empty() {
            return;
        }
        if let Err(e) = Command::new("sh")
            .args(["-c", r#"sh -c "$1" &"#, "wanythingwm", cmd])
            .status()
        {
            eprintln!("AnythingWM launch: {e}");
        }
    }
    fn select_region(&mut self, rect: Rect) {
        self.pending = None;
        if self.selection.is_some() {
            return;
        }
        let child = Command::new("sh")
            .args(["-c", &self.c.region_launcher])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
        match child {
            Ok(mut child) => {
                let stdout = child.stdout.take().unwrap();
                let fd = stdout.as_raw_fd();
                unsafe {
                    let flags = fcntl(fd, 3);
                    if flags < 0 || fcntl(fd, 4, flags | 2048) < 0 {
                        kill(-(child.id() as i32), 9);
                        let _ = child.wait();
                        return;
                    }
                }
                self.selection = Some(Selection {
                    child,
                    stdout: Some(stdout),
                    output: vec![],
                    rect: Some(rect),
                });
                unsafe {
                    wp_menu_timer(self.server, 25);
                }
            }
            Err(e) => eprintln!("AnythingWM chooser: {e}"),
        }
    }
    fn cancel_selection(&mut self) {
        self.pending = None;
        if let Some(s) = self.selection.as_mut() {
            s.cancel();
        }
    }
    fn menu_tick(&mut self) {
        let Some(s) = self.selection.as_mut() else {
            return;
        };
        s.read();
        let status = match s.child.try_wait() {
            Ok(Some(s)) if s.success() => true,
            Ok(Some(_)) => false,
            Ok(None) => {
                unsafe { wp_menu_timer(self.server, 25) };
                return;
            }
            Err(_) => false,
        };
        if s.stdout.is_some() {
            unsafe { wp_menu_timer(self.server, 25) };
            return;
        }
        let s = self.selection.take().unwrap();
        if status && self.c.mode == "canva" {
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
    }
    fn adjust_zoom(&mut self, a: &str, x: i64, y: i64) {
        let factor = 1. + self.c.zoom_step as f64 / 100.;
        let next = match a {
            "zoom_in" => self.zoom * factor,
            "zoom_out" => self.zoom / factor,
            _ => 1.,
        }
        .clamp(0.1, 4.);
        if next == self.zoom {
            return;
        }
        self.cam.0 += round(x as f64 / self.zoom - x as f64 / next);
        self.cam.1 += round(y as f64 / self.zoom - y as f64 / next);
        self.zoom = next;
        self.fullscreen = null_mut();
        self.draw(false);
    }
    fn action(&mut self, a: &str) -> bool {
        let visible = self.visible_indices();
        let n = visible.len();
        let step = round(self.c.step as f64 / self.zoom);
        if a == "save_session" {
            self.desk
                .save("wayland", &self.c, self.cam, self.zoom, self.workspace);
            return true;
        }
        if a == "quit" {
            if !self.server.is_null() {
                unsafe { wp_quit(self.server) }
            };
            return true;
        }
        if a == "close" {
            let id = self.current();
            if !id.is_null() && !self.server.is_null() {
                unsafe { wp_close(id) }
            };
            return true;
        }
        if matches!(a, "terminal" | "launcher") || a.starts_with("exec ") {
            self.pending = None;
            self.launch(match a {
                "terminal" => &self.c.terminal,
                "launcher" => &self.c.launcher,
                _ => &a[5..],
            });
            return true;
        }
        if (a.starts_with("workspace_") || a.starts_with("send_")) && self.c.mode != "dynamic" {
            return false;
        }
        self.remember();
        self.clear_drag();
        let old = self.c.mode.clone();
        if a == "cancel" {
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
            self.restore();
            self.fullscreen = null_mut();
            self.draw(true);
            return true;
        }
        if let Some((send, ws)) = a
            .strip_prefix("workspace_")
            .map(|s| (false, s))
            .or_else(|| a.strip_prefix("send_").map(|s| (true, s)))
        {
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
                if self.current().is_null() {
                    return true;
                }
                self.workspace_focus[ws] = self.current();
                self.clients[self.focus].workspace = ws;
            } else {
                self.workspace = ws;
                self.desk.selected[ws / 9] = ws;
            }
            self.restore();
            self.fullscreen = null_mut();
            self.draw(true);
            return true;
        }
        match a {
            "reload" => match config::load().and_then(|mut c| {
                c.mode = self.c.mode.clone();
                c.layout = self.c.layout.clone();
                keys(&c).map(|k| (c, k))
            }) {
                Ok((c, k)) => {
                    self.c = c;
                    self.keys = k;
                    if !self.server.is_null() {
                        unsafe { wp_background(self.server, self.c.background as u32) }
                    }
                }
                Err(e) => {
                    eprintln!("AnythingWM config rejected: {e}");
                    return true;
                }
            },
            "cycle" => {
                self.c.mode =
                    MODES[(MODES.iter().position(|m| *m == self.c.mode).unwrap() + 1) % 4].into()
            }
            "canva" | "float" | "dynamic" | "mono" => self.c.mode = a.into(),
            "niri" | "hypr" | "dwm" => {
                self.c.mode = "dynamic".into();
                self.c.layout = a.into();
            }
            "next" | "prev" | "swap_next" | "swap_prev" if n > 0 => {
                let at = visible.iter().position(|i| *i == self.focus).unwrap_or(0);
                let next = visible[(at + if a.ends_with("next") { 1 } else { n - 1 }) % n];
                if a.starts_with("swap") {
                    self.clients.swap(next, self.focus);
                }
                self.focus = next;
                self.reveal();
            }
            "grow" | "shrink" => {
                self.c.ratio = (self.c.ratio + if a == "grow" { 5 } else { -5 }).clamp(20, 90)
            }
            "zoom_in" | "zoom_out" | "zoom_reset" if self.c.mode == "canva" => {
                self.adjust_zoom(a, self.pointer.0, self.pointer.1);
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
        if self.c.mode != old {
            self.cancel_selection();
            if self.c.mode == "dynamic" {
                self.restore();
            }
        }
        self.fullscreen = null_mut();
        self.draw(true);
        true
    }
    fn key(&mut self, sym: u32, mods: u32, layer_focused: bool) -> bool {
        if let Some((_, _, action)) = self
            .keys
            .iter()
            .find(|(k, m, _)| *k == sym && *m == mods & !LOCKS)
        {
            if layer_focused && !matches!(action.as_str(), "quit" | "cancel") {
                return false;
            }
            self.action(&action.clone())
        } else {
            false
        }
    }
    fn drop_target(&self, source: Handle, x: i64, y: i64) -> Option<(usize, Rect)> {
        self.clients.iter().enumerate().find_map(|(i, v)| {
            if v.id == source || !self.visible(v) {
                return None;
            }
            let p = v.last?;
            if !p.visible {
                return None;
            }
            let (mut r, b) = (p.rect, p.border);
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
    fn button(
        &mut self,
        id: Handle,
        button: u32,
        pressed: bool,
        mods: u32,
        x: i64,
        y: i64,
    ) -> bool {
        self.pointer = (x, y);
        if !pressed {
            let Some(d) = self.drag else { return false };
            if button != d.button {
                return false;
            }
            if self.c.mode == "dynamic" {
                self.clear_drag();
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
                return true;
            }
            self.motion(x, y);
            self.clear_drag();
            if d.region && self.c.mode == "canva" {
                let r = Self::drag_rect(d, x, y);
                if r.w >= 32 && r.h >= 32 {
                    self.select_region(r.screen_to_canvas(d.cam, self.zoom));
                }
            }
            return true;
        }
        if self.drag.is_some() {
            return true;
        }
        let m = mods & !LOCKS;
        let modified = m == self.c.modifier || m == self.c.modifier | 1;
        let shift = m & 1 != 0;
        if modified && self.c.mode == "canva" && (!shift || button == 2) {
            if button == 3 && self.selection.is_some() {
                return true;
            }
            self.drag = Some(Drag {
                button,
                x,
                y,
                id: null_mut(),
                start: self.screen,
                cam: self.cam,
                edges: 0,
                region: button == 3 && !shift,
            });
            return true;
        }
        if self.c.mode == "dynamic" {
            if let Some(ws) = self
                .clients
                .iter()
                .find(|v| v.id == id && self.desk.shown(v.workspace))
                .map(|v| v.workspace)
            {
                if ws != self.workspace {
                    self.remember();
                    self.workspace = ws;
                    self.restore();
                    self.fullscreen = null_mut();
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
                && button == 1
                && self.fullscreen.is_null()
                && self.c.mode == "dynamic"
            {
                self.drag = Some(Drag {
                    button: 1,
                    id,
                    start: self.screen,
                    cam: self.cam,
                    x,
                    y,
                    edges: 0,
                    region: false,
                });
                return true;
            }
            if self.focus != i {
                self.fullscreen = null_mut();
            }
            self.focus = i;
            self.draw(true);
            if modified
                && self.fullscreen.is_null()
                && matches!(self.c.mode.as_str(), "float" | "canva")
                && button != 2
            {
                let start = if self.c.mode == "float" {
                    self.clients[i].float
                } else {
                    self.clients[i].canvas
                };
                self.drag = Some(Drag {
                    button,
                    x,
                    y,
                    id,
                    start,
                    cam: self.cam,
                    edges: if button == 3 { 2 | 8 } else { 0 },
                    region: false,
                });
                return true;
            }
        }
        modified
    }
    fn client_drag(&mut self, id: Handle, button: u32, edges: u32, x: i64, y: i64) -> bool {
        if self.drag.is_some()
            || !self.fullscreen.is_null()
            || !matches!(self.c.mode.as_str(), "float" | "canva")
        {
            return false;
        }
        let Some(i) = self
            .clients
            .iter()
            .position(|v| v.id == id && self.visible(v))
        else {
            return false;
        };
        self.focus = i;
        let start = if self.c.mode == "float" {
            self.clients[i].float
        } else {
            self.clients[i].canvas
        };
        self.drag = Some(Drag {
            button,
            x,
            y,
            id,
            start,
            cam: self.cam,
            edges,
            region: false,
        });
        true
    }
    fn motion(&mut self, x: i64, y: i64) -> bool {
        self.pointer = (x, y);
        let Some(d) = self.drag else { return false };
        if self.c.mode == "dynamic" {
            let target = self.drop_target(d.id, x, y);
            self.outline(target.map(|(_, r)| r));
            return true;
        }
        let zoom = if self.c.mode == "canva" {
            self.zoom
        } else {
            1.
        };
        let dx = round((x - d.x) as f64 / zoom);
        let dy = round((y - d.y) as f64 / zoom);
        if d.region {
            self.outline(Some(Self::drag_rect(d, x, y)));
            return true;
        }
        if d.id.is_null() {
            self.cam = (d.cam.0 - dx, d.cam.1 - dy);
        } else if let Some(v) = self.clients.iter_mut().find(|v| v.id == d.id) {
            let mut r = d.start;
            if d.edges == 0 {
                r = r.shift(dx, dy);
            } else {
                // wlr edges: top 1, bottom 2, left 4, right 8.
                if d.edges & 4 != 0 {
                    let nw = (r.w - dx).clamp(64, 30000);
                    r.x += r.w - nw;
                    r.w = nw;
                }
                if d.edges & 8 != 0 {
                    r.w = (r.w + dx).clamp(64, 30000);
                }
                if d.edges & 1 != 0 {
                    let nh = (r.h - dy).clamp(48, 30000);
                    r.y += r.h - nh;
                    r.h = nh;
                }
                if d.edges & 2 != 0 {
                    r.h = (r.h + dy).clamp(48, 30000);
                }
            }
            if self.c.mode == "float" {
                r.x = r.x.clamp(1 - r.w, self.screen.w - 1);
                r.y = r.y.clamp(1 - r.h, self.screen.h - 1);
                v.float = r;
            } else {
                v.canvas = r;
            }
        }
        self.draw(false);
        true
    }
    fn fullscreen(&mut self, id: Handle, full: bool) {
        if self.current() != id {
            return;
        }
        self.fullscreen = if full { id } else { null_mut() };
        self.draw(true);
    }
}
impl Drop for Policy {
    fn drop(&mut self) {
        if let Some(mut s) = self.selection.take() {
            s.cancel();
            let _ = s.child.wait();
        }
    }
}
// Every callback runs on the sole Wayland event-loop thread. The backend never
// retains a Rust reference; the Box outlives wp_destroy.
unsafe fn policy<'a>(p: Handle) -> &'a mut Policy {
    &mut *p.cast::<Policy>()
}
#[no_mangle]
unsafe extern "C" fn policy_output(p: Handle, w: i32, h: i32) {
    let p = policy(p);
    p.screen.w = i64::from(w.max(1));
    p.screen.h = i64::from(h.max(1));
    p.draw(false);
}
#[no_mangle]
unsafe extern "C" fn policy_map(p: Handle, id: Handle, w: i32, h: i32, transient: bool) {
    policy(p).map(id, w.into(), h.into(), transient);
}
#[no_mangle]
unsafe extern "C" fn policy_unmap(p: Handle, id: Handle) {
    policy(p).unmap(id);
}
#[no_mangle]
unsafe extern "C" fn policy_key(p: Handle, sym: u32, mods: u32, layer_focused: bool) -> bool {
    policy(p).key(sym, mods, layer_focused)
}
#[no_mangle]
unsafe extern "C" fn policy_button(
    p: Handle,
    id: Handle,
    button: u32,
    pressed: bool,
    mods: u32,
    x: f64,
    y: f64,
) -> bool {
    policy(p).button(id, button, pressed, mods, round(x), round(y))
}
#[no_mangle]
unsafe extern "C" fn policy_motion(p: Handle, x: f64, y: f64) -> bool {
    policy(p).motion(round(x), round(y))
}
#[no_mangle]
unsafe extern "C" fn policy_scroll(p: Handle, mods: u32, delta: f64, x: f64, y: f64) -> bool {
    let p = policy(p);
    if p.c.mode == "canva" && mods & !LOCKS == p.c.modifier && p.drag.is_none() && delta != 0. {
        p.adjust_zoom(
            if delta < 0. { "zoom_in" } else { "zoom_out" },
            round(x),
            round(y),
        );
        true
    } else {
        false
    }
}
#[no_mangle]
unsafe extern "C" fn policy_activate(p: Handle, id: Handle) {
    let p = policy(p);
    if let Some(i) = p.clients.iter().position(|v| v.id == id && p.visible(v)) {
        if p.focus != i {
            p.fullscreen = null_mut();
        }
        p.focus = i;
        p.reveal();
        p.draw(true);
    }
}
#[no_mangle]
unsafe extern "C" fn policy_fullscreen(p: Handle, id: Handle, full: bool) {
    policy(p).fullscreen(id, full);
}
#[no_mangle]
unsafe extern "C" fn policy_client_drag(
    p: Handle,
    id: Handle,
    b: u32,
    edges: u32,
    x: f64,
    y: f64,
) -> bool {
    policy(p).client_drag(id, b, edges, round(x), round(y))
}
#[no_mangle]
unsafe extern "C" fn policy_menu(p: Handle) {
    policy(p).menu_tick();
}
#[no_mangle]
unsafe extern "C" fn policy_started(p: Handle) {
    let p = policy(p);
    wp_background(p.server, p.c.background as u32);
    if std::env::var("ANYTHINGWM_PORTALS").as_deref() == Ok("1") {
        let mut cmd = Command::new("dbus-update-activation-environment");
        if std::env::var_os("ANYTHINGWM_SYSTEMD").is_some() {
            cmd.arg("--systemd");
        }
        if !cmd
            .args(["WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE"])
            .status()
            .is_ok_and(|s| s.success())
        {
            eprintln!("AnythingWM: failed to update portal activation environment");
        }
    }
    p.launch(&p.c.autostart);
}
fn commands() {
    let mut files = std::collections::BTreeSet::new();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    if let Ok(m) = std::fs::metadata(e.path()) {
                        if m.is_file() && m.permissions().mode() & 0o111 != 0 {
                            if let Ok(name) = e.file_name().into_string() {
                                if !name.contains('\n') {
                                    files.insert(name);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for f in files {
        println!("{f}");
    }
}
fn run() -> Result<(), String> {
    let mut args = std::env::args();
    let _ = args.next();
    match args.next().as_deref() {
        Some("--version") => {
            println!("AnythingWM {} (Wayland)", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--defaults") => {
            print!("{}", config::DEFAULT);
            return Ok(());
        }
        Some("--commands") => {
            commands();
            return Ok(());
        }
        Some("--check") => {
            let c = config::load()?;
            keys(&c)?;
            println!("AnythingWM configuration valid");
            return Ok(());
        }
        Some("--headless") => {
            std::env::set_var("WLR_BACKENDS", "headless");
            std::env::set_var("WLR_RENDERER", "pixman");
        }
        Some("--nested-x11") => {
            std::env::set_var("WLR_BACKENDS", "x11");
        }
        Some("--nested-wayland") => {
            std::env::set_var("WLR_BACKENDS", "wayland");
        }
        Some("--help") => {
            println!("AnythingWM: wanythingwm [--nested-x11 | --nested-wayland | --headless | --check | --defaults | --version | --commands]");
            return Ok(());
        }
        Some(a) => return Err(format!("unknown argument {a}")),
        None => {}
    }
    // Harness only: connect an already-open, inherited Wayland socketpair.
    // Normal sessions always create the standard named Unix socket.
    let mut test_fds = Vec::new();
    while let Some(arg) = args.next() {
        if arg != "--test-fd" {
            return Err("unexpected argument".into());
        }
        let fd = args
            .next()
            .ok_or("missing test fd")?
            .parse::<i32>()
            .ok()
            .filter(|fd| *fd >= 3)
            .ok_or("invalid test fd")?;
        if test_fds.contains(&fd) {
            return Err("duplicate test fd".into());
        }
        test_fds.push(fd);
    }
    let fd = test_fds.first().copied().unwrap_or(-1);
    if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
        return Err("XDG_RUNTIME_DIR is missing. Start a normal logged-in user session (do not run as root).".into());
    }
    if let Ok(exe) = std::env::current_exe() {
        std::env::set_var("ANYTHINGWM_BIN", exe);
    }
    let mut p = Box::new(Policy::new(config::load()?)?);
    unsafe {
        p.desk.resume(
            "wayland",
            &mut p.c,
            &mut p.cam,
            &mut p.zoom,
            &mut p.workspace,
        );
        let s = wp_create((&mut *p as *mut Policy).cast(), fd);
        if s.is_null() {
            return Err(
                "could not create compositor; check wlroots backend, renderer and seat access"
                    .into(),
            );
        }
        p.server = s;
        for fd in test_fds.into_iter().skip(1) {
            if !wp_test_attach(s, fd) {
                wp_destroy(s);
                p.server = null_mut();
                return Err("unable to attach inherited test socket".into());
            }
        }
        let code = wp_run(s);
        p.desk.save("wayland", &p.c, p.cam, p.zoom, p.workspace);
        wp_destroy(s);
        p.server = null_mut();
        if code != 0 {
            return Err("could not start the Wayland backend".into());
        }
    }
    Ok(())
}
fn main() {
    identity::set_name();
    if let Err(e) = run() {
        eprintln!("AnythingWM: {e}");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::NonNull;
    fn id(n: usize) -> Handle {
        NonNull::<u8>::dangling().as_ptr().wrapping_add(n).cast()
    }
    fn p() -> Policy {
        Policy::new(config::parse("").unwrap()).unwrap()
    }
    #[test]
    fn workspaces_and_layouts() {
        let mut p = p();
        p.map(id(1), 300, 200, false);
        p.map(id(2), 200, 100, false);
        assert_eq!(p.visible_indices().len(), 2);
        p.action("send_2");
        assert_eq!(p.visible_indices().len(), 1);
        p.action("workspace_2");
        assert_eq!(p.current(), id(2));
        assert_eq!(p.visible_indices().len(), 1);
        p.action("canva");
        assert_eq!(p.visible_indices().len(), 2);
        p.action("niri");
        assert_eq!(p.c.layout, "niri");
        assert_eq!(p.visible_indices().len(), 1);
        p.action("workspace_1");
        assert_eq!(p.current(), id(1));
        p.action("hypr");
        p.action("dwm");
        p.action("mono");
        assert!(p.clients.iter().all(|v| v.last.unwrap().full));
    }
    #[test]
    fn separate_monitors() {
        let mut p = p();
        p.desk.outputs = vec![
            Rect {
                x: 0,
                y: 0,
                w: 640,
                h: 720,
            },
            Rect {
                x: 640,
                y: 0,
                w: 640,
                h: 720,
            },
        ];
        p.map(id(1), 200, 200, false);
        p.action("monitor_next");
        p.map(id(2), 200, 200, false);
        assert!(p.clients[1].last.unwrap().rect.x >= 640);
        p.action("workspace_2");
        assert!(!p.clients[1].last.unwrap().visible);
        assert!(p.clients[0].last.unwrap().visible);
        p.action("monitor_prev");
        assert_eq!(p.current(), id(1));
        p.action("move_monitor_next");
        p.action("monitor_next");
        assert_eq!(p.current(), id(1));
        p.action("workspace_1");
        assert_eq!(p.current(), id(2));
    }
    #[test]
    fn drag_swap() {
        for mode in ["dwm", "hypr", "niri"] {
            let mut p = p();
            p.action(mode);
            p.map(id(1), 200, 200, false);
            p.map(id(2), 200, 200, false);
            let target = p.clients[0].last.unwrap().rect;
            let src = p.clients[1].last.unwrap().rect;
            let (x, y) = (target.x + target.w / 2, target.y + target.h / 2);
            for cancel in [true, false] {
                assert!(p.button(id(2), 1, true, 64, src.x + 10, src.y + 10));
                p.motion(x, y);
                if cancel {
                    p.action("cancel");
                }
                p.button(id(1), 1, false, 0, x, y);
                assert_eq!(p.clients[0].id, if cancel { id(1) } else { id(2) });
                assert_eq!(p.current(), id(2));
            }
        }
    }
    #[test]
    fn canvas_manipulation() {
        let mut p = p();
        p.action("canva");
        p.map(id(1), 300, 200, false);
        let old = p.clients[0].canvas;
        p.button(id(1), 1, true, 64, 50, 60);
        p.motion(150, 160);
        p.button(id(1), 1, false, 64, 150, 160);
        assert_eq!(p.cam, (-100, -100));
        assert_eq!(p.clients[0].canvas, old);
        p.adjust_zoom("zoom_in", 200, 200);
        assert!(p.zoom > 1.);
        let old = p.clients[0].canvas;
        p.button(id(1), 1, true, 65, 50, 60);
        p.motion(150, 160);
        p.button(id(1), 1, false, 65, 150, 160);
        assert!(p.clients[0].canvas.x > old.x);
        p.pending = Some((
            Rect {
                x: 200,
                y: 100,
                w: 500,
                h: 400,
            },
            Instant::now() + Duration::from_secs(1),
            0,
        ));
        p.map(id(2), 100, 100, true);
        assert!(p.pending.is_some());
        p.map(id(3), 100, 100, false);
        assert_eq!(p.clients[2].canvas.w, 500);
    }
    #[test]
    fn focus_and_close_removal() {
        let mut p = p();
        p.map(id(1), 100, 100, false);
        p.map(id(2), 100, 100, false);
        p.button(id(1), 1, true, 0, 0, 0);
        assert_eq!(p.current(), id(1));
        p.unmap(id(1));
        assert_eq!(p.current(), id(2));
    }
    #[test]
    fn default_bindings() {
        let c = config::parse("").unwrap();
        assert!(keys(&c).unwrap().iter().any(|(_, _, a)| a == "send_9"));
    }
}
