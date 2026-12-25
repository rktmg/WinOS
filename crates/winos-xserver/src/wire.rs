//! Request parsing, reply building and protocol errors.
use std::os::fd::OwnedFd;

/// Protocol error: `(code, offending value)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XError {
    pub code: u8,
    pub value: u32,
}
pub type XResult<T> = Result<T, XError>;

pub const BAD_REQUEST: u8 = 1;
pub const BAD_VALUE: u8 = 2;
pub const BAD_WINDOW: u8 = 3;
pub const BAD_PIXMAP: u8 = 4;
pub const BAD_ATOM: u8 = 5;
pub const BAD_MATCH: u8 = 8;
pub const BAD_DRAWABLE: u8 = 9;
pub const BAD_ACCESS: u8 = 10;
pub const BAD_ALLOC: u8 = 11;
pub const BAD_GC: u8 = 13;
pub const BAD_ID: u8 = 14;
pub const BAD_LENGTH: u8 = 16;

pub fn err<T>(code: u8, value: u32) -> XResult<T> {
    Err(XError { code, value })
}

/// Cursor over a request body (everything after the 4-byte header).
pub struct Req<'a> {
    pub data: u8,
    b: &'a [u8],
    p: usize,
}
impl<'a> Req<'a> {
    pub fn new(data: u8, b: &'a [u8]) -> Self {
        Self { data, b, p: 0 }
    }
    pub fn left(&self) -> usize {
        self.b.len() - self.p
    }
    pub fn bytes(&mut self, n: usize) -> XResult<&'a [u8]> {
        if n > self.left() {
            return err(BAD_LENGTH, 0);
        }
        self.p += n;
        Ok(&self.b[self.p - n..self.p])
    }
    pub fn skip(&mut self, n: usize) -> XResult<()> {
        self.bytes(n).map(|_| ())
    }
    pub fn u8(&mut self) -> XResult<u8> {
        Ok(self.bytes(1)?[0])
    }
    pub fn u16(&mut self) -> XResult<u16> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    pub fn i16(&mut self) -> XResult<i32> {
        Ok(self.u16()? as i16 as i32)
    }
    pub fn u32(&mut self) -> XResult<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
}

/// Little-endian output buffer.
#[derive(Default, Clone)]
pub struct Out(pub Vec<u8>);
impl Out {
    /// Reply header; the length field is patched in [`Out::finish`].
    pub fn reply(data: u8, seq: u16) -> Self {
        Self::default().u8(1).u8(data).u16(seq).u32(0)
    }
    pub fn event(code: u8, detail: u8) -> Self {
        // The sequence number is filled in per recipient.
        Self::default().u8(code).u8(detail).u16(0)
    }
    pub fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    pub fn u16(mut self, v: u16) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn i16(self, v: i32) -> Self {
        self.u16(v as i16 as u16)
    }
    pub fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn u64(mut self, v: u64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn zero(mut self, n: usize) -> Self {
        self.0.resize(self.0.len() + n, 0);
        self
    }
    pub fn raw(mut self, b: &[u8]) -> Self {
        self.0.extend(b);
        self
    }
    pub fn pad4(mut self) -> Self {
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        self
    }
    /// Pads to at least 32 bytes and writes the extra length in 4-byte units.
    pub fn finish(mut self) -> Vec<u8> {
        if self.0.len() < 32 {
            self.0.resize(32, 0);
        }
        self = self.pad4();
        let extra = ((self.0.len() - 32) / 4) as u32;
        self.0[4..8].copy_from_slice(&extra.to_le_bytes());
        self.0
    }
}

/// One queued message; at most one descriptor travels with it.
pub struct Packet {
    pub bytes: Vec<u8>,
    pub at: usize,
    pub fd: Option<OwnedFd>,
}

pub const PREDEFINED_ATOMS: [&str; 68] = [
    "PRIMARY",
    "SECONDARY",
    "ARC",
    "ATOM",
    "BITMAP",
    "CARDINAL",
    "COLORMAP",
    "CURSOR",
    "CUT_BUFFER0",
    "CUT_BUFFER1",
    "CUT_BUFFER2",
    "CUT_BUFFER3",
    "CUT_BUFFER4",
    "CUT_BUFFER5",
    "CUT_BUFFER6",
    "CUT_BUFFER7",
    "DRAWABLE",
    "FONT",
    "INTEGER",
    "PIXMAP",
    "POINT",
    "RECTANGLE",
    "RESOURCE_MANAGER",
    "RGB_COLOR_MAP",
    "RGB_BEST_MAP",
    "RGB_BLUE_MAP",
    "RGB_DEFAULT_MAP",
    "RGB_GRAY_MAP",
    "RGB_GREEN_MAP",
    "RGB_RED_MAP",
    "STRING",
    "VISUALID",
    "WINDOW",
    "WM_COMMAND",
    "WM_HINTS",
    "WM_CLIENT_MACHINE",
    "WM_ICON_NAME",
    "WM_ICON_SIZE",
    "WM_NAME",
    "WM_NORMAL_HINTS",
    "WM_SIZE_HINTS",
    "WM_ZOOM_HINTS",
    "MIN_SPACE",
    "NORM_SPACE",
    "MAX_SPACE",
    "END_SPACE",
    "SUPERSCRIPT_X",
    "SUPERSCRIPT_Y",
    "SUBSCRIPT_X",
    "SUBSCRIPT_Y",
    "UNDERLINE_POSITION",
    "UNDERLINE_THICKNESS",
    "STRIKEOUT_ASCENT",
    "STRIKEOUT_DESCENT",
    "ITALIC_ANGLE",
    "X_HEIGHT",
    "QUAD_WIDTH",
    "WEIGHT",
    "POINT_SIZE",
    "RESOLUTION",
    "COPYRIGHT",
    "NOTICE",
    "FONT_NAME",
    "FAMILY_NAME",
    "FULL_NAME",
    "CAP_HEIGHT",
    "WM_CLASS",
    "WM_TRANSIENT_FOR",
];
