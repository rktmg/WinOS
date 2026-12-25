//! Keycodes (evdev + 8, the layout Wine expects) and a US keysym table.

/// `(keycode, plain, shifted)`
pub const KEYMAP: &[(u8, u32, u32)] = &[
    (9, 0xff1b, 0xff1b),
    (10, '1' as u32, '!' as u32),
    (11, '2' as u32, '@' as u32),
    (12, '3' as u32, '#' as u32),
    (13, '4' as u32, '$' as u32),
    (14, '5' as u32, '%' as u32),
    (15, '6' as u32, '^' as u32),
    (16, '7' as u32, '&' as u32),
    (17, '8' as u32, '*' as u32),
    (18, '9' as u32, '(' as u32),
    (19, '0' as u32, ')' as u32),
    (20, '-' as u32, '_' as u32),
    (21, '=' as u32, '+' as u32),
    (22, 0xff08, 0xff08),
    (23, 0xff09, 0xfe20),
    (24, 'q' as u32, 'Q' as u32),
    (25, 'w' as u32, 'W' as u32),
    (26, 'e' as u32, 'E' as u32),
    (27, 'r' as u32, 'R' as u32),
    (28, 't' as u32, 'T' as u32),
    (29, 'y' as u32, 'Y' as u32),
    (30, 'u' as u32, 'U' as u32),
    (31, 'i' as u32, 'I' as u32),
    (32, 'o' as u32, 'O' as u32),
    (33, 'p' as u32, 'P' as u32),
    (34, '[' as u32, '{' as u32),
    (35, ']' as u32, '}' as u32),
    (36, 0xff0d, 0xff0d),
    (37, 0xffe3, 0xffe3),
    (38, 'a' as u32, 'A' as u32),
    (39, 's' as u32, 'S' as u32),
    (40, 'd' as u32, 'D' as u32),
    (41, 'f' as u32, 'F' as u32),
    (42, 'g' as u32, 'G' as u32),
    (43, 'h' as u32, 'H' as u32),
    (44, 'j' as u32, 'J' as u32),
    (45, 'k' as u32, 'K' as u32),
    (46, 'l' as u32, 'L' as u32),
    (47, ';' as u32, ':' as u32),
    (48, '\'' as u32, '"' as u32),
    (49, '`' as u32, '~' as u32),
    (50, 0xffe1, 0xffe1),
    (51, '\\' as u32, '|' as u32),
    (52, 'z' as u32, 'Z' as u32),
    (53, 'x' as u32, 'X' as u32),
    (54, 'c' as u32, 'C' as u32),
    (55, 'v' as u32, 'V' as u32),
    (56, 'b' as u32, 'B' as u32),
    (57, 'n' as u32, 'N' as u32),
    (58, 'm' as u32, 'M' as u32),
    (59, ',' as u32, '<' as u32),
    (60, '.' as u32, '>' as u32),
    (61, '/' as u32, '?' as u32),
    (62, 0xffe2, 0xffe2),
    (63, 0xffaa, 0xffaa),
    (64, 0xffe9, 0xffe9),
    (65, ' ' as u32, ' ' as u32),
    (66, 0xffe5, 0xffe5),
    (67, 0xffbe, 0xffbe),
    (68, 0xffbf, 0xffbf),
    (69, 0xffc0, 0xffc0),
    (70, 0xffc1, 0xffc1),
    (71, 0xffc2, 0xffc2),
    (72, 0xffc3, 0xffc3),
    (73, 0xffc4, 0xffc4),
    (74, 0xffc5, 0xffc5),
    (75, 0xffc6, 0xffc6),
    (76, 0xffc7, 0xffc7),
    (77, 0xff7f, 0xff7f),
    (78, 0xff14, 0xff14),
    (79, 0xff95, 0xffb7),
    (80, 0xff97, 0xffb8),
    (81, 0xff9a, 0xffb9),
    (82, 0xffad, 0xffad),
    (83, 0xff96, 0xffb4),
    (84, 0xff9d, 0xffb5),
    (85, 0xff98, 0xffb6),
    (86, 0xffab, 0xffab),
    (87, 0xff9c, 0xffb1),
    (88, 0xff99, 0xffb2),
    (89, 0xff9b, 0xffb3),
    (90, 0xff9e, 0xffb0),
    (91, 0xff9f, 0xffae),
    (95, 0xffc8, 0xffc8),
    (96, 0xffc9, 0xffc9),
    (104, 0xff8d, 0xff8d),
    (105, 0xffe4, 0xffe4),
    (106, 0xffaf, 0xffaf),
    (107, 0xff61, 0xff61),
    (108, 0xffea, 0xffea),
    (110, 0xff50, 0xff50),
    (111, 0xff52, 0xff52),
    (112, 0xff55, 0xff55),
    (113, 0xff51, 0xff51),
    (114, 0xff53, 0xff53),
    (115, 0xff57, 0xff57),
    (116, 0xff54, 0xff54),
    (117, 0xff56, 0xff56),
    (118, 0xff63, 0xff63),
    (119, 0xffff, 0xffff),
    (127, 0xff13, 0xff13),
    (133, 0xffeb, 0xffeb),
    (134, 0xffec, 0xffec),
    (135, 0xff67, 0xff67),
];

/// Keycodes that are remapped on the fly to type characters outside the US layout.
pub const SPARE: std::ops::Range<u8> = 200..208;

pub const SHIFT: u8 = 50;

/// Eight modifiers with two keycodes each: Shift, Lock, Control, Mod1..Mod5.
pub const MODIFIERS: [[u8; 2]; 8] = [[50, 62], [66, 0], [37, 105], [64, 108], [77, 0], [0, 0], [133, 134], [0, 0]];

/// Finds the key that types `c`: `(keycode, needs_shift)`.
pub fn key_for_char(c: char) -> Option<(u8, bool)> {
    let sym = match c {
        '\n' | '\r' => 0xff0d,
        '\t' => 0xff09,
        '\u{8}' => 0xff08,
        c => c as u32,
    };
    KEYMAP.iter().find(|k| k.1 == sym).map(|k| (k.0, false)).or_else(|| KEYMAP.iter().find(|k| k.2 == sym).map(|k| (k.0, true)))
}

/// Keysym for a character (Latin-1 maps directly, the rest uses the Unicode plane).
pub fn keysym_for_char(c: char) -> u32 {
    let u = c as u32;
    if u < 0x100 {
        u
    } else {
        0x0100_0000 | u
    }
}

/// Maps an Android `KeyEvent` keycode to an X keycode.
pub fn from_android(code: i32) -> Option<u8> {
    Some(match code {
        7 => 19,
        8..=16 => (code - 8 + 10) as u8,
        29..=54 => {
            const L: [u8; 26] = [38, 56, 54, 40, 26, 41, 42, 43, 31, 44, 45, 46, 58, 57, 32, 33, 24, 27, 39, 28, 30, 55, 25, 53, 29, 52];
            L[(code - 29) as usize]
        }
        19 => 111,
        20 => 116,
        21 => 113,
        22 => 114,
        55 => 59,
        56 => 60,
        57 => 64,
        58 => 108,
        59 => 50,
        60 => 62,
        61 => 23,
        62 => 65,
        66 => 36,
        67 => 22,
        68 => 49,
        69 => 20,
        70 => 21,
        71 => 34,
        72 => 35,
        73 => 51,
        74 => 47,
        75 => 48,
        76 => 61,
        92 => 112,
        93 => 117,
        111 => 9,
        112 => 119,
        113 => 37,
        114 => 105,
        115 => 66,
        116 => 78,
        117 => 133,
        118 => 134,
        120 => 107,
        121 => 127,
        122 => 110,
        123 => 115,
        124 => 118,
        131..=140 => (code - 131 + 67) as u8,
        141 => 95,
        142 => 96,
        143 => 77,
        144 => 90,
        145 => 87,
        146 => 88,
        147 => 89,
        148 => 83,
        149 => 84,
        150 => 85,
        151 => 79,
        152 => 80,
        153 => 81,
        154 => 106,
        155 => 63,
        156 => 82,
        157 => 86,
        158 => 91,
        160 => 104,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_printable_ascii_character_has_a_key() {
        for c in ' '..='~' {
            assert!(key_for_char(c).is_some(), "no key for {c:?}");
        }
        assert_eq!(key_for_char('A'), Some((38, true)));
    }
    #[test]
    fn android_letters_match_the_keymap() {
        for (i, c) in ('a'..='z').enumerate() {
            assert_eq!(from_android(29 + i as i32), key_for_char(c).map(|k| k.0), "{c}");
        }
        for (i, c) in ('1'..='9').enumerate() {
            assert_eq!(from_android(8 + i as i32), key_for_char(c).map(|k| k.0));
        }
        assert_eq!(from_android(7), key_for_char('0').map(|k| k.0));
    }
}
