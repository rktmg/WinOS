//! Software canvas. Pixels are premultiplied RGBA bytes, the layout of Android's RGBA_8888.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn inset(&self, d: f32) -> R {
        r(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    pub fn intersect(&self, o: &R) -> R {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        r(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn scaled(&self, s: f32) -> R {
        r(self.x * s, self.y * s, self.w * s, self.h * s)
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// Straight-alpha colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);
pub const fn rgb(v: u32) -> Color {
    Color((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}
impl Color {
    pub const fn a(self, a: u8) -> Color {
        Color(self.0, self.1, self.2, a)
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color(f(self.0, o.0), f(self.1, o.1), f(self.2, o.2), f(self.3, o.3))
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<[u8; 4]>,
    clip: Vec<R>,
}

#[inline]
fn over(d: &mut [u8; 4], c: Color, cover: u32) {
    let a = c.3 as u32 * cover / 255;
    if a == 0 {
        return;
    }
    let inv = 255 - a;
    let f = |s: u8, d: u8| ((s as u32 * a + d as u32 * inv + 127) / 255) as u8;
    *d = [f(c.0, d[0]), f(c.1, d[1]), f(c.2, d[2]), (a + (d[3] as u32 * inv + 127) / 255).min(255) as u8];
}

/// The same as `over` for a run of pixels with one colour and coverage.
fn over_run(run: &mut [[u8; 4]], c: Color, cover: u32) {
    let a = c.3 as u32 * cover / 255;
    match a {
        0 => {}
        255 => run.fill([c.0, c.1, c.2, 255]),
        _ => {
            let (inv, s) = (255 - a, [c.0 as u32 * a, c.1 as u32 * a, c.2 as u32 * a]);
            for d in run {
                let f = |k: usize| ((s[k] + d[k] as u32 * inv + 127) / 255) as u8;
                *d = [f(0), f(1), f(2), (a + (d[3] as u32 * inv + 127) / 255).min(255) as u8];
            }
        }
    }
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        Self { w, h, px: vec![[0; 4]; (w * h) as usize], clip: vec![r(0.0, 0.0, w as f32, h as f32)] }
    }
    pub fn clear(&mut self, c: Color) {
        let a = c.3 as u32;
        let p = |v: u8| (v as u32 * a / 255) as u8;
        self.px.fill([p(c.0), p(c.1), p(c.2), c.3]);
        self.clip.truncate(1);
    }
    pub fn clip(&self) -> R {
        *self.clip.last().unwrap()
    }
    pub fn push_clip(&mut self, c: R) {
        let c = c.intersect(&self.clip());
        self.clip.push(c);
    }
    pub fn pop_clip(&mut self) {
        if self.clip.len() > 1 {
            self.clip.pop();
        }
    }
    /// Pixel bounds of `a` within the clip.
    fn span(&self, a: R) -> (i32, i32, i32, i32) {
        let c = a.intersect(&self.clip());
        // An empty area at a fractional position would otherwise round to one row or column.
        if c.w <= 0.0 || c.h <= 0.0 {
            return (0, 0, 0, 0);
        }
        (c.x.floor() as i32, c.y.floor() as i32, (c.right().ceil() as i32).min(self.w), (c.bottom().ceil() as i32).min(self.h))
    }
    fn row(&mut self, y: i32, x0: i32, x1: i32) -> &mut [[u8; 4]] {
        let o = (y * self.w) as usize;
        &mut self.px[o + x0 as usize..o + x1 as usize]
    }
    /// Signed distance to a rounded rectangle.
    fn dist(a: &R, rad: f32, x: f32, y: f32) -> f32 {
        let (cx, cy) = a.center();
        let (qx, qy) = ((x - cx).abs() - a.w / 2.0 + rad, (y - cy).abs() - a.h / 2.0 + rad);
        let (ox, oy) = (qx.max(0.0), qy.max(0.0));
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rad
    }
    /// Columns of `x0..x1` at least `side` away from the left and right edges of `a`. A row that
    /// is nearer than that to the top or bottom edge has one distance for all of them.
    fn flat(a: &R, side: f32, x0: i32, x1: i32) -> (i32, i32) {
        let from = ((a.x + side).ceil() as i32).clamp(x0, x1);
        (from, ((a.right() - side).floor() as i32).clamp(from, x1))
    }
    pub fn fill(&mut self, a: R, rad: f32, c: Color) {
        if a.w <= 0.0 || a.h <= 0.0 {
            return;
        }
        let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
        let (x0, y0, x1, y1) = self.span(a);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let cover = |x: f32, y: f32| ((0.5 - Self::dist(&a, rad, x, y)).clamp(0.0, 1.0) * 255.0) as u32;
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            // Rows between the corners are solid up to the last pixel.
            let inner = fy > a.y + rad.max(1.0) && fy < a.bottom() - rad.max(1.0);
            let (f0, f1) = Self::flat(&a, if inner { 1.0 } else { rad.max(1.0) }, x0, x1);
            let row = self.row(y, x0, x1);
            if f0 < f1 {
                let v = if inner { 255 } else { cover(a.x + a.w / 2.0, fy) };
                over_run(&mut row[(f0 - x0) as usize..(f1 - x0) as usize], c, v);
            }
            for x in (x0..f0).chain(f1..x1) {
                over(&mut row[(x - x0) as usize], c, cover(x as f32 + 0.5, fy));
            }
        }
    }
    /// Colour change from the top left to the bottom right corner.
    pub fn gradient(&mut self, a: R, rad: f32, from: Color, to: Color) {
        if a.w <= 0.0 || a.h <= 0.0 {
            return;
        }
        let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
        let (x0, y0, x1, y1) = self.span(a);
        // Colours advance in fixed point along a row.
        let fix = |f: u8, t: u8| (f as f32 * 65536.0, (t as f32 - f as f32) * 65536.0);
        let ch = [fix(from.0, to.0), fix(from.1, to.1), fix(from.2, to.2), fix(from.3, to.3)];
        let step = ch.map(|c| (c.1 * 0.5 / a.w) as i32);
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            let at = ((x0 as f32 + 0.5 - a.x) / a.w * 0.5 + (fy - a.y) / a.h * 0.5).clamp(0.0, 1.0);
            let mut c = ch.map(|c| (c.0 + c.1 * at) as i32 + 0x4000);
            let inner = fy > a.y + rad.max(1.0) && fy < a.bottom() - rad.max(1.0);
            let (f0, f1) = Self::flat(&a, if inner { 1.0 } else { rad.max(1.0) }, x0, x1);
            let flat = if inner { 255 } else { ((0.5 - Self::dist(&a, rad, a.x + a.w / 2.0, fy)).clamp(0.0, 1.0) * 255.0) as u32 };
            for (i, d) in self.row(y, x0, x1).iter_mut().enumerate() {
                let x = x0 + i as i32;
                let v = c.map(|v| (v >> 16).clamp(0, 255) as u8);
                (0..4).for_each(|k| c[k] += step[k]);
                let cover = if x >= f0 && x < f1 { flat } else { ((0.5 - Self::dist(&a, rad, x as f32 + 0.5, fy)).clamp(0.0, 1.0) * 255.0) as u32 };
                if cover == 255 && v[3] == 255 {
                    *d = v;
                } else if cover > 0 {
                    over(d, Color(v[0], v[1], v[2], v[3]), cover);
                }
            }
        }
    }
    pub fn stroke(&mut self, a: R, rad: f32, width: f32, c: Color) {
        let (x0, y0, x1, y1) = self.span(a);
        if x0 >= x1 {
            return;
        }
        let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
        let edge = width + rad + 2.0;
        let cover = |x: f32, y: f32| {
            let d = Self::dist(&a, rad, x, y);
            ((0.5 - d).clamp(0.0, 1.0) * (d + width + 0.5).clamp(0.0, 1.0) * 255.0) as u32
        };
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            // Between the corners only the two sides are touched.
            let mid = fy > a.y + edge && fy < a.bottom() - edge;
            let (f0, f1) = Self::flat(&a, if mid { width + 2.0 } else { edge }, x0, x1);
            let row = self.row(y, x0, x1);
            if f0 < f1 && !mid {
                over_run(&mut row[(f0 - x0) as usize..(f1 - x0) as usize], c, cover(a.x + a.w / 2.0, fy));
            }
            for x in (x0..f0).chain(f1..x1) {
                over(&mut row[(x - x0) as usize], c, cover(x as f32 + 0.5, fy));
            }
        }
    }
    /// Copies a picture of the canvas' own size, except where `cover` hides it.
    pub fn blit(&mut self, img: &[[u8; 4]], cover: Option<R>) {
        self.clip.truncate(1);
        let c = cover.map_or((0, 0, 0, 0), |a| self.span(a));
        let w = self.w as usize;
        for (y, (d, s)) in self.px.chunks_exact_mut(w).zip(img.chunks_exact(w)).enumerate() {
            if (c.1..c.3).contains(&(y as i32)) {
                d[..c.0 as usize].copy_from_slice(&s[..c.0 as usize]);
                d[c.2 as usize..].copy_from_slice(&s[c.2 as usize..]);
            } else {
                d.copy_from_slice(s);
            }
        }
    }
    /// Opaque rounded panel with a slow vertical colour change over `reach` pixels, one colour per row.
    pub fn panel(&mut self, a: R, rad: f32, from: Color, to: Color, reach: f32) {
        let (x0, y0, x1, y1) = self.span(a);
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            let c = from.mix(to, ((fy - a.y) / reach).clamp(0.0, 1.0));
            let corner = fy < a.y + rad || fy > a.bottom() - rad;
            let (f0, f1) = Self::flat(&a, if corner { rad.max(1.0) } else { 1.0 }, x0, x1);
            let row = self.row(y, x0, x1);
            let cover = |x: f32| ((0.5 - Self::dist(&a, rad, x, fy)).clamp(0.0, 1.0) * 255.0) as u32;
            over_run(&mut row[(f0 - x0) as usize..(f1 - x0) as usize], c, cover(a.x + a.w / 2.0));
            for x in (x0..f0).chain(f1..x1) {
                over(&mut row[(x - x0) as usize], c, cover(x as f32 + 0.5));
            }
        }
    }
    /// Frosted glass: what is already drawn below `a`, blurred and tinted. The blur works on a small
    /// copy of the area, so it costs about as much as an ordinary translucent fill.
    pub fn acrylic(&mut self, a: R, rad: f32, tint: Color, cell: i32) {
        let (x0, y0, x1, y1) = self.span(a);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let cell = cell.max(2);
        let (gw, gh) = (((x1 - x0) / cell + 2) as usize, ((y1 - y0) / cell + 2) as usize);
        let mut g = vec![[0i32; 3]; gw * gh];
        let tap = (cell / 4).max(1) as usize;
        for (i, c) in g.iter_mut().enumerate() {
            let (cx, cy) = (x0 + (i % gw) as i32 * cell - cell / 2, y0 + (i / gw) as i32 * cell - cell / 2);
            let (mut sum, mut n) = ([0i32; 3], 0);
            for y in (cy..cy + cell).step_by(tap) {
                for x in (cx..cx + cell).step_by(tap) {
                    let p = self.px[(y.clamp(y0, y1 - 1) * self.w + x.clamp(x0, x1 - 1)) as usize];
                    (0..3).for_each(|k| sum[k] += p[k] as i32);
                    n += 1;
                }
            }
            *c = sum.map(|v| v * 16 / n);
        }
        for _ in 0..2 {
            for (step, len, lines) in [(1, gw, gh), (gw, gh, gw)] {
                let other = if step == 1 { gw } else { 1 };
                for l in 0..lines {
                    let at = |i: usize| l * other + i * step;
                    let line: Vec<[i32; 3]> = (0..len).map(|i| g[at(i)]).collect();
                    for i in 0..len {
                        let mut s = [0; 3];
                        for d in -2i32..=2 {
                            let v = line[(i as i32 + d).clamp(0, len as i32 - 1) as usize];
                            (0..3).for_each(|k| s[k] += v[k]);
                        }
                        g[at(i)] = s.map(|v| v / 5);
                    }
                }
            }
        }
        let (ta, inv) = (tint.3 as i32, 255 - tint.3 as i32);
        let t = [tint.0 as i32 * ta, tint.1 as i32 * ta, tint.2 as i32 * ta];
        let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
        for y in y0..y1 {
            let v = y - y0;
            let (gy, fy) = ((v / cell) as usize, v % cell);
            let mid: Vec<[i32; 3]> = (0..gw).map(|i| [0, 1, 2].map(|k| (g[gy * gw + i][k] * (cell - fy) + g[(gy + 1) * gw + i][k] * fy) / cell)).collect();
            let square = y as f32 >= a.y + rad && (y as f32) < a.bottom() - rad;
            for (u, d) in self.row(y, x0, x1).iter_mut().enumerate() {
                let (gx, fx) = (u / cell as usize, u as i32 % cell);
                let cover = if square { 255 } else { ((0.5 - Self::dist(&a, rad, (x0 + u as i32) as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0) * 255.0) as i32 };
                if cover == 0 {
                    continue;
                }
                for k in 0..3 {
                    let b = (mid[gx][k] * (cell - fx) + mid[gx + 1][k] * fx) / cell / 16;
                    let c = (t[k] + b * inv) / 255;
                    d[k] = (d[k] as i32 + (c - d[k] as i32) * cover / 255) as u8;
                }
                d[3] = 255;
            }
        }
    }
    /// Part of a ring from angle `from` over `len` radians, with round ends.
    pub fn arc(&mut self, cx: f32, cy: f32, rad: f32, width: f32, from: f32, len: f32, c: Color) {
        let tau = std::f32::consts::TAU;
        let ends = [from, from + len].map(|a| (cx + a.cos() * rad, cy + a.sin() * rad));
        self.paint_with(
            r(cx - rad - width, cy - rad - width, 2.0 * (rad + width), 2.0 * (rad + width)),
            |x, y| {
                let (dx, dy) = (x - cx, y - cy);
                let at = (dy.atan2(dx) - from).rem_euclid(tau);
                let d = if at <= len { (dx.hypot(dy) - rad).abs() } else { ends.iter().map(|e| (x - e.0).hypot(y - e.1)).fold(f32::MAX, f32::min) };
                (width / 2.0 + 0.5 - d).clamp(0.0, 1.0)
            },
            c,
        )
    }
    fn paint_with(&mut self, a: R, cover: impl Fn(f32, f32) -> f32, c: Color) {
        let (x0, y0, x1, y1) = self.span(a);
        if x0 >= x1 {
            return;
        }
        for y in y0..y1 {
            for (i, d) in self.row(y, x0, x1).iter_mut().enumerate() {
                let v = cover((x0 + i as i32) as f32 + 0.5, y as f32 + 0.5);
                if v > 0.0 {
                    over(d, c, (v * 255.0) as u32);
                }
            }
        }
    }
    /// Soft shadow outside of `a`.
    pub fn shadow(&mut self, a: R, rad: f32, blur: f32, dy: f32, c: Color) {
        let s = r(a.x, a.y + dy, a.w, a.h);
        let (x0, y0, x1, y1) = self.span(s.inset(-blur));
        if x0 >= x1 {
            return;
        }
        // The card covers this part, so it is skipped.
        let core = r(a.x + 2.0, a.y + rad, a.w - 4.0, a.h - 2.0 * rad);
        let cover = |x: f32, y: f32| {
            let t = (1.0 - Self::dist(&s, rad, x, y) / blur).clamp(0.0, 1.0);
            (t * t * 255.0) as u32
        };
        // Beside the card the shadow is the same in every row.
        let my = s.y + s.h / 2.0;
        let (h0, h1) = Self::flat(&s, 2.0, x0, x1);
        let side: Vec<u32> = (x0..h0).chain(h1..x1).map(|x| cover(x as f32 + 0.5, my)).collect();
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            let hidden = fy >= core.y.max(s.y + rad) && fy < core.bottom();
            let (f0, f1) = Self::flat(&s, rad.max(1.0), x0, x1);
            let row = self.row(y, x0, x1);
            if hidden {
                for (x, v) in (x0..h0).chain(h1..x1).zip(&side) {
                    over(&mut row[(x - x0) as usize], c, *v);
                }
                continue;
            }
            if f0 < f1 {
                over_run(&mut row[(f0 - x0) as usize..(f1 - x0) as usize], c, cover(s.x + s.w / 2.0, fy));
            }
            for x in (x0..f0).chain(f1..x1) {
                over(&mut row[(x - x0) as usize], c, cover(x as f32 + 0.5, fy));
            }
        }
    }
    /// Draws a coverage mask at an integer position.
    pub fn mask(&mut self, m: &[u8], mw: i32, mh: i32, x: i32, y: i32, c: Color) {
        let (x0, y0, x1, y1) = self.span(r(x as f32, y as f32, mw as f32, mh as f32));
        if x0 >= x1 {
            return;
        }
        for py in y0..y1 {
            let s = &m[((py - y) * mw + x0 - x) as usize..];
            for (d, &cov) in self.row(py, x0, x1).iter_mut().zip(s) {
                if cov != 0 {
                    over(d, c, cov as u32);
                }
            }
        }
    }
    /// Draws an image scaled into `a` with rounded corners (box filter when shrinking).
    pub fn image(&mut self, img: &Image, a: R, rad: f32) {
        let (x0, y0, x1, y1) = self.span(a);
        let (sx, sy) = (img.w as f32 / a.w, img.h as f32 / a.h);
        let n = (sx.max(sy).ceil() as i32).clamp(1, 6);
        for y in y0..y1 {
            for x in x0..x1 {
                let cover = (0.5 - Self::dist(&a, rad, x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let mut acc = [0f32; 4];
                for j in 0..n {
                    for i in 0..n {
                        let u = (x as f32 - a.x + (i as f32 + 0.5) / n as f32) * sx - 0.5;
                        let v = (y as f32 - a.y + (j as f32 + 0.5) / n as f32) * sy - 0.5;
                        let p = img.sample(u, v);
                        (0..4).for_each(|k| acc[k] += p[k]);
                    }
                }
                let k = 1.0 / (n * n) as f32;
                let al = acc[3] * k;
                if al < 0.5 {
                    continue;
                }
                let f = |v: f32| (v * k * 255.0 / al).clamp(0.0, 255.0) as u8;
                let o = (y * self.w + x) as usize;
                over(&mut self.px[o], Color(f(acc[0]), f(acc[1]), f(acc[2]), al as u8), (cover * 255.0) as u32);
            }
        }
    }
}

/// Premultiplied RGBA picture.
#[derive(Clone)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    px: Vec<[u8; 4]>,
}
impl Image {
    pub fn from_rgba(w: u32, h: u32, d: &[u8]) -> Option<Self> {
        if w == 0 || h == 0 || d.len() < (w as usize).checked_mul(h as usize)?.checked_mul(4)? {
            return None;
        }
        let px = d.chunks_exact(4).take((w * h) as usize).map(|p| {
            let a = p[3] as u32;
            [(p[0] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[2] as u32 * a / 255) as u8, p[3]]
        });
        Some(Self { w, h, px: px.collect() })
    }
    pub fn from_png(d: &[u8]) -> Option<Self> {
        let mut dec = png::Decoder::new_with_limits(d, png::Limits { bytes: 64 << 20 });
        dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut rd = dec.read_info().ok()?;
        let mut buf = vec![0; rd.output_buffer_size()];
        let i = rd.next_frame(&mut buf).ok()?;
        let rgba: Vec<u8> = match i.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
            _ => return None,
        };
        Self::from_rgba(i.width, i.height, &rgba)
    }
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (x, y) = (u.floor(), v.floor());
        let (fx, fy) = (u - x, v - y);
        let at = |x: f32, y: f32| self.px[(y.clamp(0.0, self.h as f32 - 1.0) as u32 * self.w + x.clamp(0.0, self.w as f32 - 1.0) as u32) as usize];
        let (a, b, c, d) = (at(x, y), at(x + 1.0, y), at(x, y + 1.0), at(x + 1.0, y + 1.0));
        std::array::from_fn(|k| {
            let t = a[k] as f32 * (1.0 - fx) + b[k] as f32 * fx;
            let l = c[k] as f32 * (1.0 - fx) + d[k] as f32 * fx;
            t * (1.0 - fy) + l * fy
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fill_respects_clip_and_corners() {
        let mut c = Canvas::new(20, 20);
        c.push_clip(r(0.0, 0.0, 10.0, 20.0));
        c.fill(r(0.0, 0.0, 20.0, 20.0), 6.0, rgb(0xff0000));
        assert_eq!(c.px[10 * 20 + 5], [255, 0, 0, 255]);
        assert_eq!(c.px[10 * 20 + 15], [0; 4]);
        assert_eq!(c.px[0], [0; 4]);
    }
    #[test]
    fn alpha_stays_premultiplied() {
        let mut c = Canvas::new(4, 4);
        c.fill(r(0.0, 0.0, 4.0, 4.0), 0.0, rgb(0xffffff).a(128));
        let p = c.px[5];
        assert!(p[0] <= p[3] && p[3] == 128);
    }
    #[test]
    fn shapes_outside_the_canvas_are_ignored() {
        let mut c = Canvas::new(8, 8);
        for a in [r(-50.0, -50.0, 10.0, 10.0), r(100.0, 3.0, 5.0, 5.0), r(3.0, 3.0, 0.0, 5.0)] {
            c.fill(a, 2.0, rgb(1));
            c.stroke(a, 2.0, 1.0, rgb(1));
            c.shadow(a, 2.0, 4.0, 1.0, rgb(1));
        }
    }
    /// A glyph just outside a clip that ends between two pixels once read past its mask.
    #[test]
    fn nothing_is_drawn_outside_a_fractional_clip() {
        let glyph = [255u8; 36];
        let img = Image::from_rgba(2, 2, &[255; 16]).unwrap();
        for clip in [r(0.0, 0.0, 40.0, 20.4), r(0.0, 20.4, 40.0, 19.6), r(20.4, 0.0, 19.6, 40.0), r(0.0, 0.0, 20.4, 40.0)] {
            for (x, y) in [(5, 1), (5, 14), (5, 15), (5, 20), (5, 21), (5, 38), (14, 5), (15, 5), (20, 5), (21, 5), (-9, 5), (60, 60)] {
                let mut c = Canvas::new(40, 40);
                c.push_clip(clip);
                let a = r(x as f32, y as f32, 6.0, 6.0);
                c.mask(&glyph, 6, 6, x, y, rgb(1));
                c.fill(a, 2.0, rgb(1));
                c.gradient(a, 2.0, rgb(1), rgb(2));
                c.stroke(a, 2.0, 1.0, rgb(1));
                c.shadow(a, 2.0, 3.0, 1.0, rgb(1));
                c.acrylic(a, 2.0, rgb(1).a(90), 4);
                c.arc(a.x + 3.0, a.y + 3.0, 2.0, 1.0, 0.0, 3.0, rgb(1));
                c.image(&img, a, 1.0);
                for (i, p) in c.px.iter().enumerate() {
                    let at = r((i % 40) as f32, (i / 40) as f32, 1.0, 1.0).intersect(&clip);
                    assert!(*p == [0; 4] || at.w > 0.0 && at.h > 0.0, "{clip:?} {x} {y} pixel {i}");
                }
            }
        }
    }
    /// Straight parts of a shape are drawn in runs. The result must equal the plain formula.
    #[test]
    fn runs_match_the_formula_for_every_pixel() {
        let c = Color(200, 90, 20, 160);
        for (a, rad) in
            [(r(4.0, 5.0, 40.0, 30.0), 6.0), (r(3.3, 4.7, 41.2, 29.9), 8.5), (r(10.5, 10.5, 9.0, 31.0), 20.0), (r(6.0, 20.0, 30.0, 1.0), 0.0), (r(5.2, 5.2, 12.0, 12.0), 6.0)]
        {
            let mut got = [Canvas::new(50, 50), Canvas::new(50, 50)];
            got[0].fill(a, rad, c);
            got[1].stroke(a, rad, 1.5, c);
            let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
            for i in 0..2500 {
                let d = Canvas::dist(&a, rad, (i % 50) as f32 + 0.5, (i / 50) as f32 + 0.5);
                let fill = (0.5 - d).clamp(0.0, 1.0);
                for (g, cover) in got.iter().zip([fill, fill * (d + 2.0).clamp(0.0, 1.0)]) {
                    let mut want = [0; 4];
                    over(&mut want, c, (cover * 255.0) as u32);
                    let near = g.px[i].iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1);
                    assert!(near, "{a:?} {rad} pixel {i}: {:?} {want:?}", g.px[i]);
                }
            }
        }
    }
}
