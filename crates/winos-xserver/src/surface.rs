//! 32-bit software surfaces and the X11 raster operations Wine needs.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        // An empty result has no position, so callers can slice rows with it safely.
        if r <= x || b <= y {
            return Rect::default();
        }
        Rect::new(x, y, r - x, b - y)
    }
    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, (self.x + self.w).max(o.x + o.w) - x, (self.y + self.h).max(o.y + o.h) - y)
    }
    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// Pixels are `0x00RRGGBB`; depth-1 pixmaps store 0 or 1 per pixel.
#[derive(Clone)]
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub depth: u8,
    pub px: Vec<u32>,
}

/// Raster function (X11 `GXcopy` numbering).
pub fn rop(f: u8, s: u32, d: u32) -> u32 {
    match f {
        0 => 0,
        1 => s & d,
        2 => s & !d,
        3 => s,
        4 => !s & d,
        5 => d,
        6 => s ^ d,
        7 => s | d,
        8 => !(s | d),
        9 => !(s ^ d),
        10 => !d,
        11 => s | !d,
        12 => !s,
        13 => !s | d,
        14 => !(s & d),
        _ => !0,
    }
}

impl Surface {
    pub fn new(w: i32, h: i32, depth: u8) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        Self { w, h, depth, px: vec![0; (w * h) as usize] }
    }
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
    fn mask(&self) -> u32 {
        match self.depth {
            1 => 1,
            24 => 0xff_ffff,
            _ => !0,
        }
    }
    pub fn row(&self, y: i32) -> &[u32] {
        let s = (y * self.w) as usize;
        &self.px[s..s + self.w as usize]
    }
    pub fn row_mut(&mut self, y: i32) -> &mut [u32] {
        let s = (y * self.w) as usize;
        &mut self.px[s..s + self.w as usize]
    }
    pub fn fill(&mut self, r: Rect, color: u32, f: u8) -> Rect {
        let r = r.intersect(&self.bounds());
        let m = self.mask();
        for y in r.y..r.y + r.h {
            let row = &mut self.row_mut(y)[r.x as usize..(r.x + r.w) as usize];
            if f == 3 {
                row.fill(color & m);
            } else {
                row.iter_mut().for_each(|d| *d = rop(f, color, *d) & m);
            }
        }
        r
    }
    /// Writes one row of source pixels at `(x, y)`, clipped to `clip`.
    pub fn blit_row(&mut self, x: i32, y: i32, src: &[u32], clip: &Rect, f: u8) {
        let r = Rect::new(x, y, src.len() as i32, 1).intersect(clip).intersect(&self.bounds());
        if r.is_empty() {
            return;
        }
        let m = self.mask();
        let s = &src[(r.x - x) as usize..(r.x - x + r.w) as usize];
        let d = &mut self.row_mut(r.y)[r.x as usize..(r.x + r.w) as usize];
        if f == 3 {
            d.iter_mut().zip(s).for_each(|(d, s)| *d = s & m);
        } else {
            d.iter_mut().zip(s).for_each(|(d, s)| *d = rop(f, *s, *d) & m);
        }
    }
    /// Copies a rectangle out, padding anything outside the surface with zero.
    pub fn extract(&self, r: Rect) -> Vec<u32> {
        let mut out = vec![0; (r.w.max(0) * r.h.max(0)) as usize];
        let c = r.intersect(&self.bounds());
        for y in c.y..c.y + c.h {
            let o = ((y - r.y) * r.w + (c.x - r.x)) as usize;
            out[o..o + c.w as usize].copy_from_slice(&self.row(y)[c.x as usize..(c.x + c.w) as usize]);
        }
        out
    }
    pub fn line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), color: u32, f: u8) {
        // Endpoints come from untrusted 16-bit coordinates, so the walk is bounded.
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = ((x1 - x0).signum(), (y1 - y0).signum());
        let (mut x, mut y, mut e) = (x0, y0, dx + dy);
        loop {
            self.fill(Rect::new(x, y, 1, 1), color, f);
            if (x, y) == (x1, y1) {
                break;
            }
            let e2 = 2 * e;
            if e2 >= dy {
                e += dy;
                x += sx;
            }
            if e2 <= dx {
                e += dx;
                y += sy;
            }
        }
    }
    pub fn resized(&self, w: i32, h: i32, bg: u32) -> Surface {
        let mut s = Surface::new(w, h, self.depth);
        s.px.fill(bg);
        let r = self.bounds().intersect(&s.bounds());
        for y in 0..r.h {
            s.row_mut(y)[..r.w as usize].copy_from_slice(&self.row(y)[..r.w as usize]);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fill_and_blit_clip() {
        let mut s = Surface::new(4, 4, 24);
        assert_eq!(s.fill(Rect::new(-2, -2, 4, 4), 0xffaa_bbcc, 3), Rect::new(0, 0, 2, 2));
        assert_eq!(s.px[0], 0xaa_bbcc);
        assert_eq!(s.px[2], 0);
        s.blit_row(2, 3, &[1, 2, 3, 4], &Rect::new(0, 0, 100, 100), 3);
        assert_eq!(s.row(3), &[0, 0, 1, 2]);
        s.fill(s.bounds(), 0xff_ffff, 6);
        assert_eq!(s.row(3)[2], 0xff_fffe);
    }
    #[test]
    fn extract_pads_outside() {
        let mut s = Surface::new(2, 2, 24);
        s.px.fill(7);
        assert_eq!(s.extract(Rect::new(1, 1, 2, 2)), [7, 0, 0, 0]);
    }
    #[test]
    fn line_reaches_both_ends() {
        let mut s = Surface::new(8, 8, 24);
        s.line((0, 7), (7, 0), 5, 3);
        assert_eq!((s.row(7)[0], s.row(0)[7]), (5, 5));
    }
}
