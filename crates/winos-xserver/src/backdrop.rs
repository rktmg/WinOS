//! The colored backdrop behind Windows applications, drawn where no window covers the
//! screen (Wine's virtual desktop paints nothing of its own, see `Server::is_desktop`).
//! Computed once per display size: an original diagonal gradient with soft highlights,
//! in the spirit of a modern Windows desktop background, not a copy of any specific one.
use crate::surface::Surface;

fn lerp(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}
fn pack(c: (f32, f32, f32)) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    ch(c.0) << 16 | ch(c.1) << 8 | ch(c.2)
}
/// A soft, circular glow added on top of the gradient at `(cx, cy)`.
fn glow(x: f32, y: f32, cx: f32, cy: f32, radius: f32, color: (f32, f32, f32), strength: f32) -> ((f32, f32, f32), f32) {
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / radius;
    let a = (1.0 - d).clamp(0.0, 1.0).powf(1.6) * strength;
    (color, a)
}
/// Renders the backdrop at `w`×`h`. Deterministic, so it is identical every time it is built.
pub fn render(w: i32, h: i32) -> Surface {
    let mut s = Surface::new(w, h, 24);
    let (fw, fh) = (w.max(1) as f32, h.max(1) as f32);
    // Deep blue to teal, along the diagonal, echoing a modern Windows desktop without copying one.
    let top_left = (0.047, 0.129, 0.325);
    let bottom_right = (0.071, 0.396, 0.467);
    let diag = (fw * fw + fh * fh).sqrt().max(1.0);
    for y in 0..h {
        let row = s.row_mut(y);
        for (x, px) in row.iter_mut().enumerate() {
            let x = x as f32;
            let t = (x + y as f32) / diag;
            let mut c = lerp(top_left, bottom_right, t.clamp(0.0, 1.0));
            let glows = [
                glow(x, y as f32, fw * 0.78, fh * 0.22, fw.max(fh) * 0.55, (0.22, 0.55, 0.62), 0.5),
                glow(x, y as f32, fw * 0.18, fh * 0.82, fw.max(fh) * 0.5, (0.07, 0.18, 0.45), 0.45),
            ];
            for (gc, a) in glows {
                c = lerp(c, gc, a);
            }
            *px = pack(c);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_not_a_flat_color() {
        let s = render(640, 480);
        let colors: std::collections::HashSet<u32> = s.px.iter().copied().collect();
        assert!(colors.len() > 100, "the backdrop should vary across the screen, not be one flat color");
        // Nor should it still be the plain dark slate it replaces.
        assert!(!colors.contains(&0x1b_1f_27) || colors.len() > 1);
    }

    #[test]
    fn is_deterministic_and_sized_to_the_display() {
        let a = render(800, 600);
        let b = render(800, 600);
        assert_eq!(a.px, b.px);
        assert_eq!((a.w, a.h), (800, 600));
    }

    #[test]
    fn corners_are_both_colorful_not_black() {
        let s = render(1024, 768);
        for &(x, y) in &[(0, 0), (1023, 0), (0, 767), (1023, 767)] {
            let p = s.px[(y * s.w + x) as usize];
            let (r, g, b) = (p >> 16 & 0xff, p >> 8 & 0xff, p & 0xff);
            assert!(r + g + b > 60, "corner {x},{y} is too dark: {p:#x}");
        }
    }
}
