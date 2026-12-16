use crate::{
    config::Config,
    layout::{tiles, Rect},
};
pub const MAX: usize = 8;
pub struct Desktop {
    pub selected: [usize; MAX],
    pub outputs: Vec<Rect>,
}
impl Desktop {
    pub fn new() -> Result<Self, String> {
        let mut d = Self {
            selected: std::array::from_fn(|i| i * 9),
            outputs: vec![],
        };
        if let Ok(spec) = std::env::var("ANYTHINGWM_MONITORS") {
            d.outputs = parse(&spec)?;
        }
        Ok(d)
    }
    pub fn count(&self) -> usize {
        self.outputs.len().max(1)
    }
    pub fn shown(&self, ws: usize) -> bool {
        self.selected[ws / 9] == ws
    }
    pub fn area(&self, ws: usize, screen: Rect) -> Rect {
        self.outputs.get(ws / 9).copied().unwrap_or(screen)
    }
    pub fn placements(
        &self,
        c: &Config,
        screen: Rect,
        slots: impl Iterator<Item = (usize, bool)> + Clone,
    ) -> Vec<Rect> {
        if c.mode != "dynamic" {
            return vec![];
        }
        let mut res = vec![screen; slots.clone().count()];
        for &ws in &self.selected[..self.count()] {
            let mut focus = 0;
            let mut n = 0;
            for (w, f) in slots.clone() {
                if w == ws {
                    if f {
                        focus = n;
                    }
                    n += 1;
                }
            }
            let area = self.area(ws, screen);
            let mut rs = tiles(&c.layout, n, focus, area, c.gap, c.ratio).into_iter();
            for (i, (w, _)) in slots.clone().enumerate() {
                if w == ws {
                    let mut r = rs.next().unwrap();
                    // A scrolling strip must never cover a neighboring workspace.
                    if self.count() > 1 && c.layout == "niri" {
                        let end = (r.x + r.w).min(area.w);
                        r.x = r.x.max(0);
                        r.w = (end - r.x).max(0);
                    }
                    res[i] = r.shift(area.x, area.y);
                }
            }
        }
        res
    }
}
fn parse(spec: &str) -> Result<Vec<Rect>, String> {
    let mut out: Vec<Rect> = vec![];
    for item in spec.split(';') {
        let v: Vec<i64> = item
            .split(',')
            .map(|s| s.trim().parse::<i64>())
            .collect::<Result<_, _>>()
            .map_err(|_| "Expected x,y,width,height;x,y,width,height")?;
        if v.len() != 4
            || v.iter().any(|a| !(0..=32767).contains(a))
            || v[2] < 32
            || v[3] < 32
            || out.len() >= MAX
        {
            return Err("Invalid monitor geometry".into());
        }
        let r = Rect {
            x: v[0],
            y: v[1],
            w: v[2],
            h: v[3],
        };
        if out
            .iter()
            .any(|q| r.x < q.x + q.w && q.x < r.x + r.w && r.y < q.y + q.h && q.y < r.y + r.h)
        {
            return Err("Monitor rectangles overlap".into());
        }
        out.push(r)
    }
    Ok(out)
}
#[test]
fn monitor_rectangles() {
    assert_eq!(parse("0,0,800,600;800,0,1024,768").unwrap()[1].x, 800);
    assert!(parse("0,0,800,600;400,0,800,600").is_err());
}

// Save only WM geometry and preferences. Never execute commands from a state file.
fn state_path(backend: &str) -> Option<std::path::PathBuf> {
    use std::{env, path::PathBuf};
    if env::var("ANYTHINGWM_RESTORE").as_deref() != Ok("1") {
        return None;
    }
    let dir = env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(dir.join("anythingwm").join(backend))
}
impl Desktop {
    pub fn save(&self, backend: &str, c: &Config, cam: (i64, i64), zoom: f64, ws: usize) {
        let Some(path) = state_path(backend) else {
            return;
        };
        let text = format!(
            "{} {} {} {} {} {} {} {}",
            c.mode,
            c.layout,
            c.ratio,
            cam.0,
            cam.1,
            zoom,
            ws,
            self.selected
                .iter()
                .map(|w| (w % 9).to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
        let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
        let result = (|| -> std::io::Result<()> {
            use std::{io::Write, os::unix::fs::OpenOptionsExt};
            std::fs::create_dir_all(path.parent().unwrap())?;
            let mut f = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&tmp)?;
            f.write_all(text.as_bytes())?;
            std::fs::rename(tmp, path)
        })();
        if let Err(e) = result {
            eprintln!("AnythingWM: state save failed: {e}");
        }
    }
    pub fn resume(
        &mut self,
        backend: &str,
        c: &mut Config,
        cam: &mut (i64, i64),
        zoom: &mut f64,
        ws: &mut usize,
    ) {
        let Some(path) = state_path(backend) else {
            return;
        };
        if let Ok(data) = std::fs::read_to_string(path) {
            if self.decode(&data, c, cam, zoom, ws).is_none() {
                eprintln!("AnythingWM: ignored invalid session snapshot");
            }
        }
    }
    fn decode(
        &mut self,
        text: &str,
        c: &mut Config,
        cam: &mut (i64, i64),
        zoom: &mut f64,
        ws: &mut usize,
    ) -> Option<()> {
        let mut t = text.split_whitespace();
        let mode = t.next()?;
        let layout = t.next()?;
        let ratio = t.next()?.parse::<i64>().ok()?;
        let x = t.next()?.parse::<i32>().ok()?;
        let y = t.next()?.parse::<i32>().ok()?;
        let z = t.next()?.parse::<f64>().ok()?;
        let w = t.next()?.parse::<usize>().ok()?;
        if !matches!(mode, "dynamic" | "mono" | "float" | "canva")
            || !matches!(layout, "niri" | "dwm" | "hypr")
            || !(20..=90).contains(&ratio)
            || !(0.1..=4.0).contains(&z)
            || w / 9 >= self.count()
        {
            return None;
        }
        let mut sel = self.selected;
        for (i, d) in sel.iter_mut().enumerate() {
            let n = t.next()?.parse::<usize>().ok()?;
            if n >= 9 {
                return None;
            }
            *d = i * 9 + n;
        }
        if sel[w / 9] != w || t.next().is_some() {
            return None;
        }
        self.selected = sel;
        *ws = w;
        *cam = (x.into(), y.into());
        *zoom = z;
        c.mode = mode.into();
        c.layout = layout.into();
        c.ratio = ratio;
        Some(())
    }
}
#[test]
fn recover_state() {
    let mut d = Desktop {
        selected: std::array::from_fn(|i| i * 9),
        outputs: vec![],
    };
    let mut c = crate::config::parse("").unwrap();
    let mut cam = (0, 0);
    let mut z = 1.;
    let mut w = 0;
    assert!(d
        .decode(
            "canva niri 65 -425 212 1.5 2 2 0 0 0 0 0 0 0",
            &mut c,
            &mut cam,
            &mut z,
            &mut w
        )
        .is_some());
    assert_eq!((cam, z, w), ((-425, 212), 1.5, 2));
    assert_eq!(c.mode, "canva");
    assert!(d
        .decode(
            "mono dwm 50 0 0 NaN 0 0 0 0 0 0 0 0 0",
            &mut c,
            &mut cam,
            &mut z,
            &mut w
        )
        .is_none());
    assert_eq!(c.mode, "canva");
}
