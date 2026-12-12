// Round halfway away from zero, without linking libm. Rust's float-to-int
// cast saturates at the integer bounds; use saturating adjustments as well.
pub fn round_i64(value: f64) -> i64 {
    let whole = value as i64;
    let fractional = value - whole as f64;
    if fractional >= 0.5 {
        whole.saturating_add(1)
    } else if fractional <= -0.5 {
        whole.saturating_sub(1)
    } else {
        whole
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}
impl Rect {
    pub fn canvas_to_screen(self, cam: (i64, i64), zoom: f64) -> Self {
        let x = round_i64((self.x - cam.0) as f64 * zoom);
        let y = round_i64((self.y - cam.1) as f64 * zoom);
        let right = round_i64((self.x + self.w - cam.0) as f64 * zoom);
        let bottom = round_i64((self.y + self.h - cam.1) as f64 * zoom);
        Self {
            x,
            y,
            w: (right - x).max(1),
            h: (bottom - y).max(1),
        }
    }
    pub fn screen_to_canvas(self, cam: (i64, i64), zoom: f64) -> Self {
        let x = round_i64(self.x as f64 / zoom) + cam.0;
        let y = round_i64(self.y as f64 / zoom) + cam.1;
        let right = round_i64((self.x + self.w) as f64 / zoom) + cam.0;
        let bottom = round_i64((self.y + self.h) as f64 / zoom) + cam.1;
        Self {
            x,
            y,
            w: (right - x).max(1),
            h: (bottom - y).max(1),
        }
    }
    pub fn shift(mut self, x: i64, y: i64) -> Self {
        self.x += x;
        self.y += y;
        self
    }
    pub fn screen(mut self) -> Self {
        self.w = self.w.clamp(1, 30000);
        self.h = self.h.clamp(1, 30000);
        self.x = self.x.clamp(-32000, 32000);
        self.y = self.y.clamp(-32000, 32000);
        self
    }
    fn split(self, horizontal: bool, ratio: i64, gap: i64) -> (Self, Self) {
        let length = if horizontal { self.w } else { self.h };
        let gap = gap.min((length - 2).max(0));
        let a = ((length - gap) * ratio / 100).clamp(1, (length - gap - 1).max(1));
        let b = (length - gap - a).max(1);
        if horizontal {
            (
                Self { w: a, ..self },
                Self {
                    x: self.x + a + gap,
                    w: b,
                    ..self
                },
            )
        } else {
            (
                Self { h: a, ..self },
                Self {
                    y: self.y + a + gap,
                    h: b,
                    ..self
                },
            )
        }
    }
}
pub fn tiles(layout: &str, n: usize, focus: usize, screen: Rect, g: i64, ratio: i64) -> Vec<Rect> {
    let mut area = Rect {
        x: g,
        y: g,
        w: (screen.w - 2 * g).max(1),
        h: (screen.h - 2 * g).max(1),
    };
    let mut out = Vec::with_capacity(n);
    if n == 0 {
        return out;
    }
    match layout {
        "niri" => {
            let w = (area.w * ratio / 100).max(1);
            let start = (focus as i64 * (w + g) - (area.w - w) / 2)
                .clamp(0, ((n as i64) * (w + g) - g - area.w).max(0));
            for i in 0..n {
                out.push(Rect {
                    x: g + i as i64 * (w + g) - start,
                    w,
                    ..area
                })
            }
        }
        "hypr" => {
            for i in 1..n {
                let (first, rest) =
                    area.split(area.w >= area.h, if i == 1 { ratio } else { 50 }, g);
                out.push(first);
                area = rest
            }
            out.push(area)
        }
        _ if n == 1 => out.push(area),
        _ => {
            let (master, stack) = area.split(true, ratio, g);
            out.push(master);
            let count = n as i64 - 1;
            let spacing = g.min(((stack.h - count) / (count - 1).max(1)).max(0));
            let usable = stack.h - spacing * (count - 1);
            for i in 0..count {
                out.push(Rect {
                    y: stack.y + i * spacing + i * usable / count,
                    h: ((i + 1) * usable / count - i * usable / count).max(1),
                    ..stack
                })
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    const S: Rect = Rect {
        x: 0,
        y: 0,
        w: 1200,
        h: 800,
    };
    #[test]
    fn stack() {
        let v = tiles("dwm", 4, 0, S, 8, 50);
        assert_eq!(v[0].w, 588);
        assert_eq!(v[3].y + v[3].h, 792);
    }
    #[test]
    fn splits() {
        let v = tiles("hypr", 4, 0, S, 8, 50);
        assert_eq!(v[1].w, 588);
        assert_eq!(v[2].y, v[3].y);
        assert!(v[2].x < v[3].x)
    }
    #[test]
    fn scrolling() {
        for i in 0..50 {
            let r = tiles("niri", 50, i, S, 8, 60)[i];
            assert!(r.x >= 8 && r.x + r.w <= 1192)
        }
    }
    #[test]
    fn far_away() {
        let r = S.shift(1000000000, -1000000000);
        assert_eq!(r.screen().x, 32000);
        assert_eq!(r.shift(-1000000000, 1000000000), S)
    }
    #[test]
    fn zoom_roundtrip() {
        let r = Rect {
            x: 100,
            y: -200,
            w: 400,
            h: 300,
        };
        for z in [0.1, 0.5, 1.0, 2.0, 4.0] {
            assert_eq!(
                r.canvas_to_screen((30, -60), z)
                    .screen_to_canvas((30, -60), z),
                r
            );
        }
    }
    #[test]
    fn tiny() {
        for l in ["niri", "hypr", "dwm"] {
            for r in tiles(l, 100, 0, Rect { w: 12, h: 5, ..S }, 64, 80) {
                assert!(r.w > 0 && r.h > 0)
            }
        }
    }
}

#[cfg(test)]
#[test]
fn rounding_matches_standard() {
    for x in [
        -1e30,
        -3.51,
        -3.5,
        -0.5,
        -0.49,
        0.0,
        0.49,
        0.5,
        1.5,
        3.51,
        1e30,
        f64::NAN,
    ] {
        assert_eq!(round_i64(x), x.round() as i64);
    }
}
