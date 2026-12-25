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
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
    }
    pub fn fill(&mut self, a: R, rad: f32, c: Color) {
        let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
        // Opaque interiors are written directly; only the rim needs blending.
        let edge = rad.max(1.0).ceil();
        let inner = r((a.x + 1.0).ceil(), (a.y + edge).ceil(), 0.0, 0.0);
        let (ir, ib) = ((a.right() - 1.0).floor(), (a.bottom() - edge).floor());
        if c.3 == 255 && ir - inner.x > 8.0 && ib - inner.y > 2.0 {
            let core = r(inner.x, inner.y, ir - inner.x, ib - inner.y);
            let (x0, y0, x1, y1) = self.span(core);
            if x0 < x1 {
                for y in y0..y1 {
                    self.row(y, x0, x1).fill([c.0, c.1, c.2, 255]);
                }
            }
            for part in [
                r(a.x, a.y, a.w, core.y - a.y),
                r(a.x, core.bottom(), a.w, a.bottom() - core.bottom()),
                r(a.x, core.y, core.x - a.x, core.h),
                r(core.right(), core.y, a.right() - core.right(), core.h),
            ] {
                self.push_clip(part);
                self.paint(a, rad, |_, _| c);
                self.pop_clip();
            }
            return;
        }
        self.paint(a, rad, |_, _| c)
    }
    pub fn gradient(&mut self, a: R, rad: f32, from: Color, to: Color) {
        self.paint(a, rad, |x, y| from.mix(to, ((x - a.x) / a.w * 0.5 + (y - a.y) / a.h * 0.5).clamp(0.0, 1.0)))
    }
    fn paint(&mut self, a: R, rad: f32, c: impl Fn(f32, f32) -> Color) {
        if a.w <= 0.0 || a.h <= 0.0 {
            return;
        }
        let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
        let (x0, y0, x1, y1) = self.span(a);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // Between these columns the shape is fully covered on inner rows.
        let (ix0, ix1) = ((a.x + 1.0).ceil() as i32, (a.right() - 1.0).floor() as i32);
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            let inner = fy > a.y + rad.max(1.0) && fy < a.bottom() - rad.max(1.0);
            for (i, d) in self.row(y, x0, x1).iter_mut().enumerate() {
                let x = x0 + i as i32;
                let fx = x as f32 + 0.5;
                let solid = inner && x >= ix0 && x < ix1;
                let cover = if solid { 255 } else { ((0.5 - Self::dist(&a, rad, fx, fy)).clamp(0.0, 1.0) * 255.0) as u32 };
                if cover > 0 {
                    over(d, c(fx, fy), cover);
                }
            }
        }
    }
    pub fn stroke(&mut self, a: R, rad: f32, width: f32, c: Color) {
        let (x0, y0, x1, y1) = self.span(a);
        let rad = rad.min(a.w / 2.0).min(a.h / 2.0);
        let edge = (width + rad).ceil() as i32 + 1;
        for y in y0..y1 {
            let mid = (y as f32) > a.y + edge as f32 && (y as f32) < a.bottom() - edge as f32;
            let mut x = x0;
            while x < x1 {
                // Rows between the corners only touch the two sides.
                if mid && x == (a.x.floor() as i32 + edge).max(x0) {
                    x = x.max(a.right().floor() as i32 - edge);
                    if x >= x1 {
                        break;
                    }
                }
                let d = Self::dist(&a, rad, x as f32 + 0.5, y as f32 + 0.5);
                let cover = (0.5 - d).clamp(0.0, 1.0) * (d + width + 0.5).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let o = (y * self.w + x) as usize;
                    over(&mut self.px[o], c, (cover * 255.0) as u32);
                }
                x += 1;
            }
        }
    }
    /// Soft shadow outside of `a`.
    pub fn shadow(&mut self, a: R, rad: f32, blur: f32, dy: f32, c: Color) {
        let s = r(a.x, a.y + dy, a.w, a.h);
        let (x0, y0, x1, y1) = self.span(s.inset(-blur));
        // The card covers this part, so it is skipped.
        let core = r(a.x + 2.0, a.y + rad, a.w - 4.0, a.h - 2.0 * rad);
        for y in y0..y1 {
            let mut x = x0 - 1;
            while x + 1 < x1 {
                x += 1;
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                if core.contains(fx, fy) {
                    x = (core.right() as i32).max(x);
                    continue;
                }
                let t = (1.0 - Self::dist(&s, rad, fx, fy) / blur).clamp(0.0, 1.0);
                if t > 0.0 {
                    let o = (y * self.w + x) as usize;
                    over(&mut self.px[o], c, (t * t * 255.0) as u32);
                }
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
}
