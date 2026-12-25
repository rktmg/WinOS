//! The desktop picture: mountain ridges in front of a soft light. Computed once for every display
//! size and theme, so no image file is needed and it is sharp on every screen.
use crate::canvas::{rgb, Color};

struct Scene {
    sky: [Color; 3],
    light: Color,
    /// Crest and foot colour of each ridge, far to near.
    ridges: [[Color; 2]; 6],
    stars: bool,
}
const DAY: Scene = Scene {
    sky: [rgb(0x17569f), rgb(0x418ed3), rgb(0xb7dcf3)],
    light: rgb(0xfff1d6),
    ridges: [
        [rgb(0xa9d3ef), rgb(0x86bfe6)],
        [rgb(0x7db9e6), rgb(0x559fd9)],
        [rgb(0x4e9cdd), rgb(0x2c7cc6)],
        [rgb(0x2f86d6), rgb(0x1562b0)],
        [rgb(0x1c6cc4), rgb(0x0c4a93)],
        [rgb(0x1257a8), rgb(0x072f69)],
    ],
    stars: false,
};
const NIGHT: Scene = Scene {
    sky: [rgb(0x070d1f), rgb(0x10224a), rgb(0x2c4f8a)],
    light: rgb(0xb9d2ff),
    ridges: [
        [rgb(0x34588f), rgb(0x2a4a7e)],
        [rgb(0x28487d), rgb(0x1e3a69)],
        [rgb(0x1d3b6c), rgb(0x152c56)],
        [rgb(0x152e5a), rgb(0x0e2145)],
        [rgb(0x0f2247), rgb(0x091733)],
        [rgb(0x0a1833), rgb(0x050d1f)],
    ],
    stars: true,
};

/// Pseudo-random value from 0 to 1 for a whole number.
fn noise(n: i32) -> f32 {
    let x = (n as u32).wrapping_mul(0x9e37_79b1) ^ 0x5bd1_e995;
    let x = (x ^ x >> 15).wrapping_mul(0x85eb_ca6b);
    ((x ^ x >> 13) & 0xffff) as f32 / 65535.0
}
/// Height of a ridge above its base line at `x`, about 0 to 1.
fn crest(x: f32, layer: usize) -> f32 {
    let seed = layer as i32 * 977;
    let sharp = 1.0 - layer as f32 / 5.0;
    let (mut sum, mut amp, mut freq) = (0.0, 0.52, 3.1 - layer as f32 * 0.32);
    for octave in 0..5 {
        let p = x * freq + 40.0;
        let (i, f) = (p.floor(), p.fract());
        let (a, b) = (noise(i as i32 * 7 + seed + octave * 131), noise((i as i32 + 1) * 7 + seed + octave * 131));
        // Far ridges have straight, pointed flanks. Near ones are smooth.
        let f = f * sharp + (f * f * (3.0 - 2.0 * f)) * (1.0 - sharp);
        sum += (a + (b - a) * f) * amp;
        amp *= if octave == 0 { 0.52 } else { 0.42 * (0.35 + 0.65 * sharp) };
        freq *= 2.13;
    }
    sum
}

pub fn render(w: i32, h: i32, dark: bool) -> Vec<[u8; 4]> {
    let s = if dark { NIGHT } else { DAY };
    let (wf, hf) = (w as f32, h as f32);
    // Horizontal scale follows the shorter side, so a phone and a tablet show the same shapes.
    let unit = wf.min(hf) * 1.25;
    let (lx, ly, lr) = (wf * 0.70, hf * 0.40, wf.min(hf) * 0.62);
    let tops: Vec<[f32; 6]> =
        (0..w).map(|x| std::array::from_fn(|l| hf * (0.55 + 0.082 * l as f32) - (crest(x as f32 / unit, l) - 0.42) * hf.min(unit * 1.3) * (0.44 - 0.055 * l as f32))).collect();
    const DITHER: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
    let f = |c: Color| [c.0 as f32, c.1 as f32, c.2 as f32];
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
    let (sky, light) = (s.sky.map(f), f(s.light));
    let ridges = s.ridges.map(|r| r.map(f));
    let mut px = vec![[0u8; 4]; (w * h) as usize];
    for (y, row) in px.chunks_exact_mut(w as usize).enumerate() {
        let yf = y as f32;
        let t = (yf / (hf * 0.66)).min(1.0);
        let base = if t < 0.55 { mix(sky[0], sky[1], t / 0.55) } else { mix(sky[1], sky[2], (t - 0.55) / 0.45) };
        for (x, d) in row.iter_mut().enumerate() {
            let top = &tops[x];
            // The nearest ridge that covers this pixel completely; farther ones are hidden.
            let near = (0..6).rev().find(|l| yf >= top[*l] + 1.0);
            let glow = |k: f32| {
                let (dx, dy) = (x as f32 - lx, yf - ly);
                let v = (1.0 - (dx * dx + dy * dy).sqrt() / lr).max(0.0);
                v * v * k
            };
            let shade = |l: usize| {
                let depth = ((yf - top[l]) / (hf * 0.20)).clamp(0.0, 1.0);
                let c = mix(ridges[l][0], ridges[l][1], depth);
                // Light catches the crest, more on the side that faces it.
                let next = tops[(x + 2).min(tops.len() - 1)][l];
                let side = ((x as f32 - lx) / (wf * 0.1)).clamp(-1.0, 1.0);
                let facing = ((top[l] - next) * side * -0.5).clamp(-0.6, 1.0);
                let rim = (1.0 - (yf - top[l]) / (unit * 0.016)).clamp(0.0, 1.0);
                mix(c, light, rim * rim * (0.16 + 0.18 * facing).max(0.0) + glow(0.20 - 0.03 * l as f32))
            };
            let mut c = match near {
                Some(l) => shade(l),
                None => {
                    let mut c = mix(base, light, glow(0.75));
                    if s.stars && yf < hf * 0.5 {
                        let n = noise((y as i32 / 3) * 7919 + x as i32 / 3);
                        if n > 0.9988 && y % 3 == 1 && x % 3 == 1 {
                            c = mix(c, [255.0; 3], 0.75);
                        }
                    }
                    c
                }
            };
            // Soft edge of the ridge that starts within this pixel.
            for (l, top) in top.iter().enumerate().skip(near.map_or(0, |l| l + 1)) {
                let cover = (yf + 1.0 - top).clamp(0.0, 1.0);
                if cover > 0.0 {
                    c = mix(c, shade(l), cover);
                }
            }
            let e = DITHER[(y % 4) * 4 + x % 4] / 16.0;
            *d = [(c[0] + e) as u8, (c[1] + e) as u8, (c[2] + e) as u8, 255];
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Names of desktop icons are white, so the sky behind them must stay dark enough.
    #[test]
    fn icon_names_stay_readable_on_the_sky() {
        for (w, h) in [(108, 234), (234, 108), (200, 125)] {
            for dark in [false, true] {
                let px = render(w, h, dark);
                assert_eq!(px.len(), (w * h) as usize);
                assert!(px.iter().all(|p| p[3] == 255));
                let light = |v: u8| ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4);
                let row = &px[(h / 8 * w) as usize..][..w as usize / 2];
                let worst = row.iter().map(|p| 0.2126 * light(p[0]) + 0.7152 * light(p[1]) + 0.0722 * light(p[2])).fold(0.0, f32::max);
                assert!(1.05 / (worst + 0.05) > 4.5, "{w}x{h} dark {dark}: contrast {}", 1.05 / (worst + 0.05));
            }
        }
    }
}
