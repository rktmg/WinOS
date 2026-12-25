//! Text and icon rasterisation with caches.
use crate::canvas::{Canvas, Color};
use ab_glyph::{Font, FontRef, FontVec, GlyphId, PxScale, ScaleFont};
use std::collections::HashMap;
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

struct Glyph {
    w: i32,
    h: i32,
    dx: i32,
    dy: i32,
    cov: Vec<u8>,
}
enum Face {
    Built(FontRef<'static>),
    Loaded(Box<FontVec>),
}
impl Face {
    fn id(&self, c: char) -> GlyphId {
        match self {
            Face::Built(f) => f.glyph_id(c),
            Face::Loaded(f) => f.glyph_id(c),
        }
    }
    fn advance(&self, g: GlyphId, px: f32) -> f32 {
        match self {
            Face::Built(f) => f.as_scaled(px).h_advance(g),
            Face::Loaded(f) => f.as_scaled(px).h_advance(g),
        }
    }
    fn raster(&self, g: GlyphId, px: f32) -> Glyph {
        let glyph = g.with_scale(PxScale::from(px));
        let o = match self {
            Face::Built(f) => f.outline_glyph(glyph),
            Face::Loaded(f) => f.outline_glyph(glyph),
        };
        let Some(o) = o else { return Glyph { w: 0, h: 0, dx: 0, dy: 0, cov: vec![] } };
        let b = o.px_bounds();
        let (w, h) = (b.width() as i32, b.height() as i32);
        let mut cov = vec![0u8; (w * h) as usize];
        o.draw(|x, y, c| {
            if let Some(p) = cov.get_mut((y as i32 * w + x as i32) as usize) {
                *p = (c.min(1.0) * 255.0) as u8;
            }
        });
        Glyph { w, h, dx: b.min.x as i32, dy: b.min.y as i32, cov }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Semibold,
}

pub struct Text {
    /// Regular, semibold, then fallbacks.
    faces: Vec<Face>,
    pending: Vec<&'static str>,
    pick: HashMap<(char, Weight), (usize, GlyphId)>,
    glyphs: HashMap<(usize, u16, u32), Glyph>,
    icons: HashMap<(usize, bool, u32), Vec<u8>>,
}

/// Fonts every Android phone has, for scripts that Inter lacks.
const SYSTEM: [&str; 7] = [
    "/system/fonts/NotoSansDevanagari-Regular.otf",
    "/system/fonts/NotoSansDevanagari-VF.ttf",
    "/system/fonts/NotoSansCJK-Regular.ttc",
    "/system/fonts/NotoNaskhArabic-Regular.ttf",
    "/system/fonts/NotoSansThai-Regular.ttf",
    "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
    "/system/fonts/Roboto-Regular.ttf",
];

impl Default for Text {
    fn default() -> Self {
        let f = |d: &'static [u8]| Face::Built(FontRef::try_from_slice(d).expect("bundled font"));
        Self {
            faces: vec![f(include_bytes!("../assets/Inter_400Regular.ttf")), f(include_bytes!("../assets/Inter_600SemiBold.ttf"))],
            pending: SYSTEM.to_vec(),
            pick: HashMap::new(),
            glyphs: HashMap::new(),
            icons: HashMap::new(),
        }
    }
}
impl Text {
    fn find(&mut self, c: char, w: Weight) -> (usize, GlyphId) {
        if let Some(&p) = self.pick.get(&(c, w)) {
            return p;
        }
        let first = (w == Weight::Semibold) as usize;
        let mut hit = None;
        let mut i = first;
        while hit.is_none() {
            if i >= self.faces.len() {
                // Large system fonts are loaded only when a character needs them.
                if self.pending.is_empty() {
                    break;
                }
                let p = self.pending.remove(0);
                match std::fs::read(p).ok().and_then(|d| FontVec::try_from_vec_and_index(d, 0).ok()) {
                    Some(f) => self.faces.push(Face::Loaded(Box::new(f))),
                    None => continue,
                }
            }
            let g = self.faces[i].id(c);
            if g.0 != 0 {
                hit = Some((i, g));
            }
            i = if i < 2 { 2 } else { i + 1 };
        }
        let p = hit.unwrap_or((first, GlyphId(0)));
        self.pick.insert((c, w), p);
        p
    }
    pub fn width(&mut self, s: &str, px: f32, w: Weight) -> f32 {
        s.chars()
            .map(|c| {
                let (f, g) = self.find(c, w);
                self.faces[f].advance(g, px)
            })
            .sum()
    }
    /// Draws one line with its baseline at `y`. Returns the advance.
    pub fn draw(&mut self, cv: &mut Canvas, s: &str, x: f32, y: f32, px: f32, w: Weight, c: Color) -> f32 {
        if self.glyphs.len() > 6000 {
            self.glyphs.clear();
        }
        let mut at = x;
        for ch in s.chars() {
            let (f, g) = self.find(ch, w);
            let face = &self.faces[f];
            let gl = self.glyphs.entry((f, g.0, px.to_bits())).or_insert_with(|| face.raster(g, px));
            if gl.w > 0 {
                cv.mask(&gl.cov, gl.w, gl.h, at.round() as i32 + gl.dx, y.round() as i32 + gl.dy, c);
            }
            at += self.faces[f].advance(g, px);
        }
        at - x
    }
    /// Shortens `s` with an ellipsis to fit `max`.
    pub fn fit(&mut self, s: &str, px: f32, w: Weight, max: f32) -> String {
        if self.width(s, px, w) <= max {
            return s.into();
        }
        let dots = self.width("…", px, w);
        let (mut out, mut used) = (String::new(), dots);
        for c in s.chars() {
            used += self.width(c.encode_utf8(&mut [0; 4]), px, w);
            if used > max {
                break;
            }
            out.push(c);
        }
        out.trim_end().to_string() + "…"
    }
    pub fn wrap(&mut self, s: &str, px: f32, w: Weight, max: f32) -> Vec<String> {
        let mut out = vec![];
        for para in s.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.width(&next, px, w) <= max {
                    line = next;
                    continue;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                // Words wider than a line (paths) are broken anywhere.
                for c in word.chars() {
                    if self.width(&line, px, w) + self.width(c.encode_utf8(&mut [0; 4]), px, w) > max && !line.is_empty() {
                        out.push(std::mem::take(&mut line));
                    }
                    line.push(c);
                }
            }
            out.push(line);
        }
        out
    }
    /// Draws an icon from the 24-unit set into a square at `(x, y)`.
    pub fn icon(&mut self, cv: &mut Canvas, name: &str, filled: bool, x: f32, y: f32, size: f32, c: Color) {
        let Some(i) = crate::icon_data::ICONS.iter().position(|i| i.0 == name) else {
            debug_assert!(false, "unknown icon {name}");
            return;
        };
        let n = size.round().max(1.0) as u32;
        let m = self.icons.entry((i, filled, n)).or_insert_with(|| {
            let d = if filled { crate::icon_data::ICONS[i].2 } else { crate::icon_data::ICONS[i].1 };
            icon_mask(d, n)
        });
        cv.mask(m, n as i32, n as i32, x.round() as i32, y.round() as i32, c);
    }
}
fn icon_mask(d: &str, n: u32) -> Vec<u8> {
    use svgtypes::SimplePathSegment as S;
    let mut p = PathBuilder::new();
    for s in svgtypes::SimplifyingPathParser::from(d).flatten() {
        match s {
            S::MoveTo { x, y } => p.move_to(x as f32, y as f32),
            S::LineTo { x, y } => p.line_to(x as f32, y as f32),
            S::Quadratic { x1, y1, x, y } => p.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
            S::CurveTo { x1, y1, x2, y2, x, y } => p.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32),
            S::ClosePath => p.close(),
        }
    }
    let Some(mut m) = Mask::new(n, n) else { return vec![] };
    if let Some(p) = p.finish() {
        m.fill_path(&p, FillRule::Winding, true, Transform::from_scale(n as f32 / 24.0, n as f32 / 24.0));
    }
    m.data().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_fits_and_wraps() {
        let mut t = Text::default();
        let s = t.fit("A very long application name", 14.0, Weight::Regular, 80.0);
        assert!(s.ends_with('…') && t.width(&s, 14.0, Weight::Regular) <= 80.0);
        for l in t.wrap("C:\\Program Files\\Some Very Long Folder Name\\program.exe and more", 14.0, Weight::Regular, 90.0) {
            assert!(t.width(&l, 14.0, Weight::Regular) <= 90.0, "{l}");
        }
    }
    #[test]
    fn every_icon_has_visible_pixels() {
        for i in crate::icon_data::ICONS {
            for d in [i.1, i.2] {
                assert!(icon_mask(d, 24).iter().filter(|&&p| p > 100).count() > 8, "{} is empty", i.0);
            }
        }
    }
}
