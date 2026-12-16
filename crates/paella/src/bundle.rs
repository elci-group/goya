//! `POLLO-SCENE/1`: the portable draw-op bundle Pollo plays back.
//! Specified in docs/POLLO-SCENE-1.md; the C++ reader is pollo/core/bundle.cpp.
//! All integers little-endian; every offset is checked against the file.

pub const MAGIC: &[u8; 4] = b"PSCN";
pub const VERSION: u16 = 1;
pub const HEADER: usize = 64;
pub const OP: usize = 24;
pub const SPRITE: usize = 20;
pub const BUTTON: usize = 56;
pub const NONE: u32 = u32::MAX;

pub const MAX_DIM: u32 = 8192;
pub const MAX_OPS: u32 = 1 << 20;
pub const MAX_SPRITES: u32 = 1 << 16;
pub const MAX_BUTTONS: u32 = 4096;
pub const MAX_STRINGS: u32 = 1 << 20;
pub const MAX_PIXELS: u32 = 256 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Rect { rect: [f32; 4], rgba: [u8; 4] },
    Sprite { index: u32, alpha: f32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sprite {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// Premultiplied RGBA8, `w * h * 4` bytes.
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub name: String,
    pub iden: Option<String>,
    pub rect: [i32; 4],
    pub focus_sprite: u32,
    /// How many base ops precede the focus ring in the reference display list.
    pub focus_insert: u32,
    /// Up, down, left, right.
    pub nav: [u32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    pub width: u32,
    pub height: u32,
    pub ops: Vec<Op>,
    pub sprites: Vec<Sprite>,
    pub buttons: Vec<Button>,
    pub initial_focus: u32,
}

fn put32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

impl Bundle {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut strings = Vec::new();
        let mut string = |s: &str| -> (u32, u32) {
            let off = strings.len() as u32;
            strings.extend_from_slice(s.as_bytes());
            (off, s.len() as u32)
        };
        let mut buttons = Vec::with_capacity(self.buttons.len() * BUTTON);
        for b in &self.buttons {
            let (no, nl) = string(&b.name);
            let (io, il) = match &b.iden {
                Some(s) => string(s),
                None => (NONE, NONE),
            };
            for x in [no, nl, io, il] {
                put32(&mut buttons, x);
            }
            for x in b.rect {
                put32(&mut buttons, x as u32);
            }
            put32(&mut buttons, b.focus_sprite);
            put32(&mut buttons, b.focus_insert);
            for x in b.nav {
                put32(&mut buttons, x);
            }
        }
        let mut pixels = Vec::new();
        let mut sprites = Vec::with_capacity(self.sprites.len() * SPRITE);
        for s in &self.sprites {
            if s.pixels.len() as u64 != u64::from(s.w) * u64::from(s.h) * 4 {
                return Err("sprite pixel count mismatch".into());
            }
            put32(&mut sprites, s.x as u32);
            put32(&mut sprites, s.y as u32);
            put32(&mut sprites, s.w);
            put32(&mut sprites, s.h);
            put32(&mut sprites, pixels.len() as u32);
            pixels.extend_from_slice(&s.pixels);
        }
        let mut ops = Vec::with_capacity(self.ops.len() * OP);
        for op in &self.ops {
            match op {
                Op::Rect { rect, rgba } => {
                    ops.extend_from_slice(&[1, 0, 0, 0]);
                    for f in rect {
                        ops.extend_from_slice(&f.to_le_bytes());
                    }
                    ops.extend_from_slice(rgba);
                }
                Op::Sprite { index, alpha } => {
                    ops.extend_from_slice(&[2, 0, 0, 0]);
                    put32(&mut ops, *index);
                    ops.extend_from_slice(&alpha.to_le_bytes());
                    ops.extend_from_slice(&[0; 12]);
                }
            }
        }
        if self.width == 0
            || self.height == 0
            || self.width > MAX_DIM
            || self.height > MAX_DIM
            || self.ops.len() as u64 > u64::from(MAX_OPS)
            || self.sprites.len() as u64 > u64::from(MAX_SPRITES)
            || self.buttons.len() as u64 > u64::from(MAX_BUTTONS)
            || strings.len() as u64 > u64::from(MAX_STRINGS)
            || pixels.len() as u64 > u64::from(MAX_PIXELS)
        {
            return Err("bundle exceeds POLLO-SCENE/1 limits".into());
        }
        let op_off = HEADER;
        let sp_off = op_off + ops.len();
        let bt_off = sp_off + sprites.len();
        let st_off = bt_off + buttons.len();
        let px_off = st_off + strings.len();
        let total = px_off + pixels.len();
        if total > u32::MAX as usize {
            return Err("bundle larger than 4 GiB".into());
        }
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(HEADER as u16).to_le_bytes());
        for x in [
            self.width,
            self.height,
            total as u32,
            self.ops.len() as u32,
            op_off as u32,
            self.sprites.len() as u32,
            sp_off as u32,
            self.buttons.len() as u32,
            bt_off as u32,
            st_off as u32,
            strings.len() as u32,
            px_off as u32,
            pixels.len() as u32,
            self.initial_focus,
        ] {
            put32(&mut out, x);
        }
        debug_assert_eq!(out.len(), HEADER);
        out.extend(ops);
        out.extend(sprites);
        out.extend(buttons);
        out.extend(strings);
        out.extend(pixels);
        Ok(out)
    }

    /// Bounds-checked decode, mirroring pollo/core/bundle.cpp.
    pub fn decode(b: &[u8]) -> Result<Bundle, String> {
        let u = |o: usize| -> Result<u32, String> {
            b.get(o..o + 4)
                .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
                .ok_or(format!("read past end at {o:#x}"))
        };
        if b.len() < HEADER || &b[..4] != MAGIC {
            return Err("not a POLLO-SCENE bundle".into());
        }
        let version = u16::from_le_bytes([b[4], b[5]]);
        if version != VERSION || u16::from_le_bytes([b[6], b[7]]) as usize != HEADER {
            return Err(format!("unsupported bundle version {version}"));
        }
        let (width, height, total) = (u(8)?, u(12)?, u(16)?);
        if total as usize != b.len() {
            return Err(format!("size field {total} but {} bytes", b.len()));
        }
        if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
            return Err(format!("frame {width}x{height} out of range"));
        }
        let (nops, op_off, nsp, sp_off, nbt, bt_off) =
            (u(20)?, u(24)?, u(28)?, u(32)?, u(36)?, u(40)?);
        let (st_off, st_len, px_off, px_len, initial_focus) =
            (u(44)?, u(48)?, u(52)?, u(56)?, u(60)?);
        if nops > MAX_OPS
            || nsp > MAX_SPRITES
            || nbt > MAX_BUTTONS
            || st_len > MAX_STRINGS
            || px_len > MAX_PIXELS
        {
            return Err("bundle exceeds POLLO-SCENE/1 limits".into());
        }
        let within = |off: u32, len: u64| -> Result<(), String> {
            if u64::from(off) + len > b.len() as u64 || (off as usize) < HEADER {
                Err(format!("section {off:#x}+{len:#x} outside the bundle"))
            } else {
                Ok(())
            }
        };
        within(op_off, u64::from(nops) * OP as u64)?;
        within(sp_off, u64::from(nsp) * SPRITE as u64)?;
        within(bt_off, u64::from(nbt) * BUTTON as u64)?;
        within(st_off, u64::from(st_len))?;
        within(px_off, u64::from(px_len))?;
        let mut sprites = Vec::new();
        for i in 0..nsp as usize {
            let o = sp_off as usize + i * SPRITE;
            let (x, y, w, h, po) = (
                u(o)? as i32,
                u(o + 4)? as i32,
                u(o + 8)?,
                u(o + 12)?,
                u(o + 16)?,
            );
            if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM {
                return Err(format!("sprite {i} is {w}x{h}"));
            }
            let len = u64::from(w) * u64::from(h) * 4;
            if u64::from(po) + len > u64::from(px_len) {
                return Err(format!("sprite {i} pixels outside the pixel section"));
            }
            let start = px_off as usize + po as usize;
            sprites.push(Sprite {
                x,
                y,
                w,
                h,
                pixels: b[start..start + len as usize].to_vec(),
            });
        }
        let mut ops = Vec::new();
        for i in 0..nops as usize {
            let o = op_off as usize + i * OP;
            let f =
                |k: usize| f32::from_le_bytes(b[o + 4 + 4 * k..o + 8 + 4 * k].try_into().unwrap());
            match b[o] {
                1 => {
                    let rect = [f(0), f(1), f(2), f(3)];
                    if rect.iter().any(|v| !v.is_finite()) {
                        return Err(format!("op {i}: non-finite rect"));
                    }
                    ops.push(Op::Rect {
                        rect,
                        rgba: b[o + 20..o + 24].try_into().unwrap(),
                    });
                }
                2 => {
                    let index = u(o + 4)?;
                    let alpha = f32::from_le_bytes(b[o + 8..o + 12].try_into().unwrap());
                    if index >= nsp || !(0.0..=1.0).contains(&alpha) {
                        return Err(format!("op {i}: sprite {index} alpha {alpha}"));
                    }
                    ops.push(Op::Sprite { index, alpha });
                }
                k => return Err(format!("op {i}: unknown kind {k}")),
            }
        }
        let string = |off: u32, len: u32| -> Result<String, String> {
            if u64::from(off) + u64::from(len) > u64::from(st_len) {
                return Err("string outside the string section".into());
            }
            let s = st_off as usize + off as usize;
            String::from_utf8(b[s..s + len as usize].to_vec())
                .map_err(|_| "string not UTF-8".into())
        };
        let mut buttons = Vec::new();
        for i in 0..nbt as usize {
            let o = bt_off as usize + i * BUTTON;
            let name = string(u(o)?, u(o + 4)?)?;
            let iden = if u(o + 8)? == NONE {
                None
            } else {
                Some(string(u(o + 8)?, u(o + 12)?)?)
            };
            let rect = [
                u(o + 16)? as i32,
                u(o + 20)? as i32,
                u(o + 24)? as i32,
                u(o + 28)? as i32,
            ];
            let focus_sprite = u(o + 32)?;
            let focus_insert = u(o + 36)?;
            let nav = [u(o + 40)?, u(o + 44)?, u(o + 48)?, u(o + 52)?];
            if (focus_sprite != NONE && focus_sprite >= nsp)
                || focus_insert > nops
                || nav.iter().any(|&n| n != NONE && n >= nbt)
            {
                return Err(format!("button {i} references outside the bundle"));
            }
            buttons.push(Button {
                name,
                iden,
                rect,
                focus_sprite,
                focus_insert,
                nav,
            });
        }
        if initial_focus != NONE && initial_focus >= nbt {
            return Err("initial focus outside the button table".into());
        }
        Ok(Bundle {
            width,
            height,
            ops,
            sprites,
            buttons,
            initial_focus,
        })
    }

    /// The frame for `focus`, premultiplied RGBA8 on opaque white. Same
    /// arithmetic as pollo/core/compose.cpp.
    pub fn compose(&self, focus: Option<usize>) -> Vec<u8> {
        let (w, h) = (self.width as usize, self.height as usize);
        let mut px = vec![255u8; w * h * 4];
        let focus = focus
            .and_then(|f| self.buttons.get(f))
            .filter(|b| b.focus_sprite != NONE);
        for (i, op) in self.ops.iter().enumerate() {
            if let Some(b) = focus {
                if b.focus_insert as usize == i {
                    self.blit(&mut px, b.focus_sprite as usize, 1.0);
                }
            }
            match op {
                Op::Rect { rect, rgba } => fill_rect(&mut px, w, h, *rect, *rgba),
                Op::Sprite { index, alpha } => self.blit(&mut px, *index as usize, *alpha),
            }
        }
        if let Some(b) = focus {
            if b.focus_insert as usize == self.ops.len() {
                self.blit(&mut px, b.focus_sprite as usize, 1.0);
            }
        }
        px
    }

    fn blit(&self, px: &mut [u8], index: usize, alpha: f32) {
        let s = &self.sprites[index];
        let (fw, fh) = (self.width as i64, self.height as i64);
        let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u32;
        for sy in 0..s.h as i64 {
            let y = s.y as i64 + sy;
            if y < 0 || y >= fh {
                continue;
            }
            for sx in 0..s.w as i64 {
                let x = s.x as i64 + sx;
                if x < 0 || x >= fw {
                    continue;
                }
                let si = ((sy * s.w as i64 + sx) * 4) as usize;
                let di = ((y * fw + x) * 4) as usize;
                let src = [
                    s.pixels[si],
                    s.pixels[si + 1],
                    s.pixels[si + 2],
                    s.pixels[si + 3],
                ]
                .map(|c| div255(u32::from(c) * a));
                let inv = 255 - src[3];
                for c in 0..4 {
                    px[di + c] = (src[c] + div255(u32::from(px[di + c]) * inv)).min(255) as u8;
                }
            }
        }
    }
}

/// Exact `round(x / 255)` for `x <= 255 * 255`.
pub fn div255(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

/// Area coverage of an axis-aligned rect over each pixel, source-over.
pub fn fill_rect(px: &mut [u8], w: usize, h: usize, r: [f32; 4], rgba: [u8; 4]) {
    let (x0, y0, x1, y1) = (
        r[0].max(0.0),
        r[1].max(0.0),
        r[2].min(w as f32),
        r[3].min(h as f32),
    );
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let cover = |lo: f32, hi: f32, p: usize| -> f32 {
        (hi.min(p as f32 + 1.0) - lo.max(p as f32)).clamp(0.0, 1.0)
    };
    for y in y0.floor() as usize..(y1.ceil() as usize).min(h) {
        let cy = cover(y0, y1, y);
        for x in x0.floor() as usize..(x1.ceil() as usize).min(w) {
            let c = cy * cover(x0, x1, x);
            let a = (f32::from(rgba[3]) * c).round() as u32;
            if a == 0 {
                continue;
            }
            let i = (y * w + x) * 4;
            let src = [
                div255(u32::from(rgba[0]) * a),
                div255(u32::from(rgba[1]) * a),
                div255(u32::from(rgba[2]) * a),
                a,
            ];
            let inv = 255 - a;
            for k in 0..4 {
                px[i + k] = (src[k] + div255(u32::from(px[i + k]) * inv)).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn tiny() -> Bundle {
        Bundle {
            width: 64,
            height: 32,
            ops: vec![
                Op::Rect {
                    rect: [0.0, 0.0, 64.0, 32.0],
                    rgba: [16, 16, 24, 255],
                },
                Op::Rect {
                    rect: [4.5, 4.5, 30.25, 20.0],
                    rgba: [85, 85, 85, 255],
                },
                Op::Sprite {
                    index: 0,
                    alpha: 1.0,
                },
            ],
            sprites: vec![Sprite {
                x: 6,
                y: 6,
                w: 2,
                h: 2,
                pixels: vec![0, 0, 0, 255, 0, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 64],
            }],
            buttons: vec![
                Button {
                    name: "go".into(),
                    iden: Some("Go".into()),
                    rect: [4, 4, 30, 20],
                    focus_sprite: 0,
                    focus_insert: 2,
                    nav: [NONE, NONE, NONE, 1],
                },
                Button {
                    name: "stop".into(),
                    iden: None,
                    rect: [34, 4, 60, 20],
                    focus_sprite: NONE,
                    focus_insert: 3,
                    nav: [NONE, NONE, 0, NONE],
                },
            ],
            initial_focus: 0,
        }
    }

    #[test]
    fn roundtrip() {
        let b = tiny();
        let bytes = b.encode().unwrap();
        assert_eq!(Bundle::decode(&bytes).unwrap(), b);
    }

    #[test]
    fn every_truncation_and_single_byte_flip_is_handled() {
        let bytes = tiny().encode().unwrap();
        for n in 0..bytes.len() {
            assert!(Bundle::decode(&bytes[..n]).is_err(), "truncated to {n}");
        }
        // Flips must never panic; header flips must be refused or decode to
        // something still in bounds.
        for i in 0..bytes.len() {
            for bit in [0x01u8, 0x80] {
                let mut m = bytes.clone();
                m[i] ^= bit;
                if let Ok(b) = Bundle::decode(&m) {
                    let _ = b.compose(Some(0));
                }
            }
        }
    }

    #[test]
    fn compose_is_opaque_and_focus_changes_pixels() {
        let b = tiny();
        let a = b.compose(None);
        let f = b.compose(Some(0));
        assert!(a.chunks(4).all(|p| p[3] == 255));
        assert_ne!(a, f);
    }

    #[test]
    fn div255_is_exact() {
        for x in 0..=255 * 255u32 {
            assert_eq!(div255(x), (f64::from(x) / 255.0).round() as u32, "{x}");
        }
    }
}
