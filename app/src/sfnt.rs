//! A small OpenType (sfnt) reader and writer: tables as raw bytes, plus the few tables the merge rewrites
//! (glyf/loca, hmtx, cmap, name, COLR v0 arrays, CPAL). Only TrueType outlines (glyf) are rewritten; any other
//! table is copied as it is.

use std::collections::BTreeMap;

pub type Tag = [u8; 4];

pub fn u16_at(d: &[u8], o: usize) -> u16 {
    d.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).unwrap_or(0)
}
pub fn i16_at(d: &[u8], o: usize) -> i16 {
    u16_at(d, o) as i16
}
pub fn u32_at(d: &[u8], o: usize) -> u32 {
    d.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(0)
}
pub fn put_u16(d: &mut [u8], o: usize, v: u16) {
    d[o..o + 2].copy_from_slice(&v.to_be_bytes());
}
pub fn put_u32(d: &mut [u8], o: usize, v: u32) {
    d[o..o + 4].copy_from_slice(&v.to_be_bytes());
}

#[derive(Clone, Debug, Default)]
pub struct Font {
    pub tables: BTreeMap<Tag, Vec<u8>>,
}

/// Number of faces in a file (1 for a plain .ttf, n for a .ttc).
pub fn face_count(data: &[u8]) -> u32 {
    if data.get(0..4) == Some(b"ttcf") { u32_at(data, 8) } else { 1 }
}

impl Font {
    pub fn parse(data: &[u8], index: u32) -> Result<Font, String> {
        let start = if data.get(0..4) == Some(b"ttcf") {
            let n = u32_at(data, 8);
            if index >= n {
                return Err(format!("the collection has {n} faces"));
            }
            u32_at(data, 12 + 4 * index as usize) as usize
        } else {
            0
        };
        let version = u32_at(data, start);
        if version != 0x0001_0000 && &data.get(start..start + 4).unwrap_or(&[]) != b"OTTO" && &data.get(start..start + 4).unwrap_or(&[]) != b"true" {
            return Err("not an OpenType font".into());
        }
        let n = u16_at(data, start + 4) as usize;
        let mut tables = BTreeMap::new();
        for i in 0..n {
            let r = start + 12 + 16 * i;
            let tag: Tag = data.get(r..r + 4).ok_or("truncated table directory")?.try_into().unwrap();
            let off = u32_at(data, r + 8) as usize;
            let len = u32_at(data, r + 12) as usize;
            let bytes = data.get(off..off + len).ok_or_else(|| format!("table {} is outside the file", tag_str(&tag)))?;
            tables.insert(tag, bytes.to_vec());
        }
        for need in [b"head", b"maxp", b"cmap", b"hhea", b"hmtx", b"name"] {
            if !tables.contains_key(need) {
                return Err(format!("the font has no {} table", tag_str(need)));
            }
        }
        Ok(Font { tables })
    }

    pub fn get(&self, tag: &Tag) -> Option<&[u8]> {
        self.tables.get(tag).map(|v| v.as_slice())
    }
    pub fn has(&self, tag: &Tag) -> bool {
        self.tables.contains_key(tag)
    }

    pub fn num_glyphs(&self) -> usize {
        u16_at(self.get(b"maxp").unwrap_or(&[]), 4) as usize
    }
    pub fn upem(&self) -> u16 {
        u16_at(self.get(b"head").unwrap_or(&[]), 18)
    }
    pub fn is_truetype(&self) -> bool {
        self.has(b"glyf") && self.has(b"loca")
    }

    /// Writes the font with the tables in tag order, each 4-byte aligned, with checksums and head's
    /// checkSumAdjustment.
    pub fn serialize(&self) -> Vec<u8> {
        let n = self.tables.len();
        let mut entry = 1u16;
        let mut log2 = 0u16;
        while (entry as usize) * 2 <= n {
            entry *= 2;
            log2 += 1;
        }
        let search = entry * 16;
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(n as u16).to_be_bytes());
        out.extend_from_slice(&search.to_be_bytes());
        out.extend_from_slice(&log2.to_be_bytes());
        out.extend_from_slice(&((n as u16) * 16 - search).to_be_bytes());
        let dir_at = out.len();
        out.resize(dir_at + 16 * n, 0);
        let mut head_at = None;
        for (i, (tag, data)) in self.tables.iter().enumerate() {
            let mut data = data.clone();
            if tag == b"head" && data.len() >= 12 {
                put_u32(&mut data, 8, 0);
            }
            let off = out.len();
            if tag == b"head" {
                head_at = Some(off);
            }
            out.extend_from_slice(&data);
            while out.len() % 4 != 0 {
                out.push(0);
            }
            let r = dir_at + 16 * i;
            out[r..r + 4].copy_from_slice(tag);
            let sum = checksum(&data);
            put_u32(&mut out, r + 4, sum);
            put_u32(&mut out, r + 8, off as u32);
            put_u32(&mut out, r + 12, data.len() as u32);
        }
        if let Some(h) = head_at {
            let total = checksum(&out);
            put_u32(&mut out, h + 8, 0xB1B0_AFBAu32.wrapping_sub(total));
        }
        out
    }
}

pub fn tag_str(t: &Tag) -> String {
    String::from_utf8_lossy(t).into_owned()
}

pub fn checksum(d: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in d.chunks(4) {
        let mut b = [0u8; 4];
        b[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(b));
    }
    sum
}

// ---------------------------------------------------------------- glyf / loca

pub fn read_glyphs(f: &Font) -> Result<Vec<Vec<u8>>, String> {
    let head = f.get(b"head").ok_or("no head")?;
    let loca = f.get(b"loca").ok_or("no loca")?;
    let glyf = f.get(b"glyf").ok_or("no glyf")?;
    let long = i16_at(head, 50) == 1;
    let n = f.num_glyphs();
    let at = |i: usize| -> usize { if long { u32_at(loca, 4 * i) as usize } else { u16_at(loca, 2 * i) as usize * 2 } };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (at(i), at(i + 1));
        if b < a || b > glyf.len() {
            return Err(format!("glyph {i} has a bad loca entry"));
        }
        out.push(glyf[a..b].to_vec());
    }
    Ok(out)
}

/// Writes glyf and loca (long offsets) and updates maxp.numGlyphs and head.indexToLocFormat.
pub fn write_glyphs(f: &mut Font, glyphs: &[Vec<u8>]) {
    let mut glyf = Vec::new();
    let mut loca = Vec::with_capacity(4 * (glyphs.len() + 1));
    for g in glyphs {
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        glyf.extend_from_slice(g);
        while glyf.len() % 4 != 0 {
            glyf.push(0);
        }
    }
    loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
    f.tables.insert(*b"glyf", glyf);
    f.tables.insert(*b"loca", loca);
    if let Some(h) = f.tables.get_mut(b"head") {
        put_u16(h, 50, 1);
    }
    if let Some(m) = f.tables.get_mut(b"maxp") {
        put_u16(m, 4, glyphs.len() as u16);
    }
}

/// A decoded simple glyph (points in font units), or a composite one kept as components.
#[derive(Clone, Debug)]
pub enum Glyph {
    Empty,
    Simple { ends: Vec<u16>, points: Vec<(i32, i32, bool)> },
    Composite { comps: Vec<Component> },
}

#[derive(Clone, Debug)]
pub struct Component {
    pub flags: u16,
    pub glyph: u16,
    pub arg1: i32,
    pub arg2: i32,
    /// raw scale words (F2Dot14), 0, 1, 2 or 4 of them as in the file
    pub scale: Vec<i16>,
}

const ARGS_ARE_WORDS: u16 = 0x0001;
const ARGS_ARE_XY: u16 = 0x0002;
const HAVE_SCALE: u16 = 0x0008;
const MORE: u16 = 0x0020;
const HAVE_XY_SCALE: u16 = 0x0040;
const HAVE_2X2: u16 = 0x0080;
const HAVE_INSTRUCTIONS: u16 = 0x0100;

pub fn decode_glyph(d: &[u8]) -> Result<Glyph, String> {
    if d.len() < 10 {
        return Ok(Glyph::Empty);
    }
    let nc = i16_at(d, 0);
    if nc >= 0 {
        let nc = nc as usize;
        let ends: Vec<u16> = (0..nc).map(|i| u16_at(d, 10 + 2 * i)).collect();
        let npts = ends.last().map(|e| *e as usize + 1).unwrap_or(0);
        let ilen = u16_at(d, 10 + 2 * nc) as usize;
        let mut p = 12 + 2 * nc + ilen;
        let mut flags = Vec::with_capacity(npts);
        while flags.len() < npts {
            let fl = *d.get(p).ok_or("truncated glyph flags")?;
            p += 1;
            flags.push(fl);
            if fl & 8 != 0 {
                let rep = *d.get(p).ok_or("truncated glyph flags")?;
                p += 1;
                for _ in 0..rep {
                    flags.push(fl);
                }
            }
        }
        flags.truncate(npts);
        let read = |short: u8, same: u8, p: &mut usize| -> Result<Vec<i32>, String> {
            let mut v = 0i32;
            let mut out = Vec::with_capacity(npts);
            for fl in &flags {
                if fl & short != 0 {
                    let b = *d.get(*p).ok_or("truncated coordinates")? as i32;
                    *p += 1;
                    v += if fl & same != 0 { b } else { -b };
                } else if fl & same == 0 {
                    v += i16_at(d, *p) as i32;
                    if *p + 2 > d.len() {
                        return Err("truncated coordinates".into());
                    }
                    *p += 2;
                }
                out.push(v);
            }
            Ok(out)
        };
        let xs = read(0x02, 0x10, &mut p)?;
        let ys = read(0x04, 0x20, &mut p)?;
        let points = (0..npts).map(|i| (xs[i], ys[i], flags[i] & 1 != 0)).collect();
        Ok(Glyph::Simple { ends, points })
    } else {
        let mut p = 10;
        let mut comps = Vec::new();
        loop {
            let flags = u16_at(d, p);
            let glyph = u16_at(d, p + 2);
            p += 4;
            let (arg1, arg2) = if flags & ARGS_ARE_WORDS != 0 {
                let r = if flags & ARGS_ARE_XY != 0 {
                    (i16_at(d, p) as i32, i16_at(d, p + 2) as i32)
                } else {
                    (u16_at(d, p) as i32, u16_at(d, p + 2) as i32)
                };
                p += 4;
                r
            } else {
                let (a, b) = (*d.get(p).ok_or("truncated component")?, *d.get(p + 1).ok_or("truncated component")?);
                p += 2;
                if flags & ARGS_ARE_XY != 0 { (a as i8 as i32, b as i8 as i32) } else { (a as i32, b as i32) }
            };
            let n = if flags & HAVE_SCALE != 0 {
                1
            } else if flags & HAVE_XY_SCALE != 0 {
                2
            } else if flags & HAVE_2X2 != 0 {
                4
            } else {
                0
            };
            let scale = (0..n).map(|i| i16_at(d, p + 2 * i)).collect();
            p += 2 * n;
            comps.push(Component { flags: flags & !HAVE_INSTRUCTIONS, glyph, arg1, arg2, scale });
            if flags & MORE == 0 {
                break;
            }
            if p >= d.len() {
                return Err("truncated composite glyph".into());
            }
        }
        Ok(Glyph::Composite { comps })
    }
}

/// Encodes a glyph without hinting instructions. `bbox` is recomputed for simple glyphs; composites keep the
/// box given (the caller scales it).
pub fn encode_glyph(g: &Glyph, composite_bbox: (i16, i16, i16, i16)) -> Vec<u8> {
    match g {
        Glyph::Empty => Vec::new(),
        Glyph::Simple { ends, points } => {
            if points.is_empty() {
                return Vec::new();
            }
            let clamp = |v: i32| v.clamp(i16::MIN as i32, i16::MAX as i32);
            let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for (x, y, _) in points {
                x0 = x0.min(*x);
                y0 = y0.min(*y);
                x1 = x1.max(*x);
                y1 = y1.max(*y);
            }
            let mut out = Vec::new();
            out.extend_from_slice(&(ends.len() as i16).to_be_bytes());
            for v in [x0, y0, x1, y1] {
                out.extend_from_slice(&(clamp(v) as i16).to_be_bytes());
            }
            for e in ends {
                out.extend_from_slice(&e.to_be_bytes());
            }
            out.extend_from_slice(&0u16.to_be_bytes());
            let (mut flags, mut xb, mut yb) = (Vec::new(), Vec::new(), Vec::new());
            let (mut px, mut py) = (0i32, 0i32);
            for (x, y, on) in points {
                let (dx, dy) = (x - px, y - py);
                px = *x;
                py = *y;
                let mut fl = if *on { 1u8 } else { 0 };
                if dx == 0 {
                    fl |= 0x10;
                } else if dx.abs() < 256 {
                    fl |= 0x02 | if dx > 0 { 0x10 } else { 0 };
                    xb.push(dx.unsigned_abs() as u8);
                } else {
                    xb.extend_from_slice(&(clamp(dx) as i16).to_be_bytes());
                }
                if dy == 0 {
                    fl |= 0x20;
                } else if dy.abs() < 256 {
                    fl |= 0x04 | if dy > 0 { 0x20 } else { 0 };
                    yb.push(dy.unsigned_abs() as u8);
                } else {
                    yb.extend_from_slice(&(clamp(dy) as i16).to_be_bytes());
                }
                flags.push(fl);
            }
            out.extend_from_slice(&flags);
            out.extend_from_slice(&xb);
            out.extend_from_slice(&yb);
            out
        }
        Glyph::Composite { comps } => {
            let mut out = Vec::new();
            out.extend_from_slice(&(-1i16).to_be_bytes());
            for v in [composite_bbox.0, composite_bbox.1, composite_bbox.2, composite_bbox.3] {
                out.extend_from_slice(&v.to_be_bytes());
            }
            for (i, c) in comps.iter().enumerate() {
                let words = c.arg1 < i8::MIN as i32 || c.arg1 > i8::MAX as i32 || c.arg2 < i8::MIN as i32 || c.arg2 > i8::MAX as i32
                    || (c.flags & ARGS_ARE_XY == 0 && (c.arg1 > 255 || c.arg2 > 255));
                let mut fl = c.flags & !(ARGS_ARE_WORDS | MORE | HAVE_INSTRUCTIONS);
                if words {
                    fl |= ARGS_ARE_WORDS;
                }
                if i + 1 < comps.len() {
                    fl |= MORE;
                }
                out.extend_from_slice(&fl.to_be_bytes());
                out.extend_from_slice(&c.glyph.to_be_bytes());
                if words {
                    out.extend_from_slice(&(c.arg1 as i16).to_be_bytes());
                    out.extend_from_slice(&(c.arg2 as i16).to_be_bytes());
                } else if c.flags & ARGS_ARE_XY != 0 {
                    out.push(c.arg1 as i8 as u8);
                    out.push(c.arg2 as i8 as u8);
                } else {
                    out.push(c.arg1 as u8);
                    out.push(c.arg2 as u8);
                }
                for s in &c.scale {
                    out.extend_from_slice(&s.to_be_bytes());
                }
            }
            out
        }
    }
}

pub fn glyph_bbox(d: &[u8]) -> (i16, i16, i16, i16) {
    (i16_at(d, 2), i16_at(d, 4), i16_at(d, 6), i16_at(d, 8))
}

// ---------------------------------------------------------------- hmtx

pub fn read_hmtx(f: &Font) -> Vec<(u16, i16)> {
    let n = f.num_glyphs();
    let hhea = f.get(b"hhea").unwrap_or(&[]);
    let hmtx = f.get(b"hmtx").unwrap_or(&[]);
    let long = (u16_at(hhea, 34) as usize).clamp(1, n.max(1));
    let mut out = Vec::with_capacity(n);
    let mut last = 0;
    for i in 0..n {
        if i < long {
            last = u16_at(hmtx, 4 * i);
            out.push((last, i16_at(hmtx, 4 * i + 2)));
        } else {
            out.push((last, i16_at(hmtx, 4 * long + 2 * (i - long))));
        }
    }
    out
}

pub fn write_hmtx(f: &mut Font, m: &[(u16, i16)]) {
    let mut out = Vec::with_capacity(4 * m.len());
    for (a, l) in m {
        out.extend_from_slice(&a.to_be_bytes());
        out.extend_from_slice(&l.to_be_bytes());
    }
    f.tables.insert(*b"hmtx", out);
    let max_adv = m.iter().map(|x| x.0).max().unwrap_or(0);
    if let Some(h) = f.tables.get_mut(b"hhea") {
        put_u16(h, 34, m.len() as u16);
        put_u16(h, 10, max_adv);
    }
}

// ---------------------------------------------------------------- cmap

/// The Unicode mapping of the font (code point -> glyph id), from the best subtable.
pub fn read_cmap(f: &Font) -> BTreeMap<u32, u16> {
    let d = f.get(b"cmap").unwrap_or(&[]);
    let n = u16_at(d, 2) as usize;
    let mut best: Option<(u8, usize)> = None;
    for i in 0..n {
        let r = 4 + 8 * i;
        let (pid, eid, off) = (u16_at(d, r), u16_at(d, r + 2), u32_at(d, r + 4) as usize);
        let fmt = u16_at(d, off);
        let rank = match (pid, eid, fmt) {
            (3, 10, 12) => 5,
            (0, 4, 12) | (0, 6, 13) => 4,
            (3, 1, 4) => 3,
            (0, _, 4) => 2,
            (3, 0, 4) => 1,
            _ => 0,
        };
        if rank > 0 && best.is_none_or(|(b, _)| rank > b) {
            best = Some((rank, off));
        }
    }
    let mut out = BTreeMap::new();
    let Some((_, off)) = best else { return out };
    let s = &d[off.min(d.len())..];
    match u16_at(s, 0) {
        4 => {
            let segx2 = u16_at(s, 6) as usize;
            let ends = 14;
            let starts = ends + segx2 + 2;
            let deltas = starts + segx2;
            let ranges = deltas + segx2;
            for i in 0..segx2 / 2 {
                let (end, start) = (u16_at(s, ends + 2 * i) as u32, u16_at(s, starts + 2 * i) as u32);
                let delta = u16_at(s, deltas + 2 * i);
                let ro = u16_at(s, ranges + 2 * i) as usize;
                if start > end {
                    continue;
                }
                for c in start..=end {
                    if c == 0xFFFF {
                        continue;
                    }
                    let g = if ro == 0 {
                        (c as u16).wrapping_add(delta)
                    } else {
                        let at = ranges + 2 * i + ro + 2 * (c - start) as usize;
                        let g = u16_at(s, at);
                        if g == 0 { 0 } else { g.wrapping_add(delta) }
                    };
                    if g != 0 {
                        out.insert(c, g);
                    }
                }
            }
        }
        12 | 13 => {
            let fmt = u16_at(s, 0);
            let n = u32_at(s, 12) as usize;
            for i in 0..n {
                let r = 16 + 12 * i;
                let (a, b, g) = (u32_at(s, r), u32_at(s, r + 4), u32_at(s, r + 8));
                if b < a || b > 0x10FFFF {
                    continue;
                }
                for c in a..=b {
                    let gid = if fmt == 12 { g + (c - a) } else { g };
                    if gid != 0 && gid < 0x10000 {
                        out.insert(c, gid as u16);
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// The format 14 subtable (Unicode variation sequences), raw, if the font has one.
pub fn read_cmap14(f: &Font) -> Option<Vec<u8>> {
    let d = f.get(b"cmap")?;
    let n = u16_at(d, 2) as usize;
    for i in 0..n {
        let r = 4 + 8 * i;
        let off = u32_at(d, r + 4) as usize;
        if u16_at(d, r) == 0 && u16_at(d, r + 2) == 5 && u16_at(d, off) == 14 {
            let len = u32_at(d, off + 2) as usize;
            return d.get(off..off + len).map(|s| s.to_vec());
        }
    }
    None
}

fn cmap4(map: &BTreeMap<u32, u16>) -> Option<Vec<u8>> {
    // contiguous code point runs; a run with one delta is a delta segment, otherwise it uses glyphIdArray
    let bmp: Vec<(u32, u16)> = map.iter().filter(|(c, _)| **c < 0xFFFF).map(|(c, g)| (*c, *g)).collect();
    let mut segs: Vec<(u32, u32, Vec<u16>)> = Vec::new();
    for (c, g) in bmp {
        match segs.last_mut() {
            Some((_, end, gs)) if *end + 1 == c => {
                *end = c;
                gs.push(g);
            }
            _ => segs.push((c, c, vec![g])),
        }
    }
    segs.push((0xFFFF, 0xFFFF, vec![0]));
    let n = segs.len();
    let (mut ends, mut starts, mut deltas, mut ranges, mut ids) = (vec![], vec![], vec![], vec![], Vec::<u16>::new());
    // glyphIdArray entries are addressed relative to each idRangeOffset slot, filled after
    let mut pending: Vec<(usize, Vec<u16>)> = Vec::new();
    for (i, (s, e, gs)) in segs.iter().enumerate() {
        starts.push(*s as u16);
        ends.push(*e as u16);
        let d0 = gs[0].wrapping_sub(*s as u16);
        let one_delta = gs.iter().enumerate().all(|(k, g)| g.wrapping_sub((*s + k as u32) as u16) == d0);
        if *s == 0xFFFF {
            deltas.push(1u16);
            ranges.push(0u16);
        } else if one_delta {
            deltas.push(d0);
            ranges.push(0);
        } else {
            deltas.push(0);
            ranges.push(0);
            pending.push((i, gs.clone()));
        }
    }
    for (i, gs) in pending {
        // offset from &idRangeOffset[i] to glyphIdArray[start]
        let off = 2 * (n - i) + 2 * ids.len();
        if off > 0xFFFF {
            return None;
        }
        ranges[i] = off as u16;
        ids.extend(gs);
    }
    let len = 16 + 8 * n + 2 * ids.len();
    if len > 0xFFFF {
        return None;
    }
    let mut out = Vec::with_capacity(len);
    let mut e = 1u16;
    let mut l = 0u16;
    while (e as usize) * 2 <= n {
        e *= 2;
        l += 1;
    }
    for v in [4u16, len as u16, 0, (2 * n) as u16, 2 * e, l, (2 * n) as u16 - 2 * e] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    for v in &ends {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(&0u16.to_be_bytes());
    for arr in [&starts, &deltas, &ranges, &ids] {
        for v in arr.iter() {
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    Some(out)
}

fn cmap12(map: &BTreeMap<u32, u16>) -> Vec<u8> {
    let mut groups: Vec<(u32, u32, u32)> = Vec::new();
    for (c, g) in map {
        match groups.last_mut() {
            Some((s, e, g0)) if *e + 1 == *c && *g0 + (*c - *s) == *g as u32 => *e = *c,
            _ => groups.push((*c, *c, *g as u32)),
        }
    }
    let mut out = Vec::with_capacity(16 + 12 * groups.len());
    out.extend_from_slice(&12u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&((16 + 12 * groups.len()) as u32).to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    for (s, e, g) in groups {
        for v in [s, e, g] {
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    out
}

/// Writes a cmap with (3,1) format 4 for the BMP, (3,10) format 12 for everything and the format 14 subtable
/// given (variation sequences), if any.
pub fn write_cmap(f: &mut Font, map: &BTreeMap<u32, u16>, uvs: Option<&[u8]>) {
    let mut subs: Vec<((u16, u16), Vec<u8>)> = Vec::new();
    if let Some(u) = uvs {
        subs.push(((0, 5), u.to_vec()));
    }
    if let Some(t4) = cmap4(map) {
        subs.push(((3, 1), t4));
    }
    subs.push(((3, 10), cmap12(map)));
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&(subs.len() as u16).to_be_bytes());
    let mut off = 4 + 8 * subs.len();
    for ((p, e), data) in &subs {
        out.extend_from_slice(&p.to_be_bytes());
        out.extend_from_slice(&e.to_be_bytes());
        out.extend_from_slice(&(off as u32).to_be_bytes());
        off += data.len();
    }
    for (_, data) in &subs {
        out.extend_from_slice(data);
    }
    f.tables.insert(*b"cmap", out);
}

// ---------------------------------------------------------------- name

#[derive(Clone, Debug)]
pub struct NameRecord {
    pub platform: u16,
    pub encoding: u16,
    pub language: u16,
    pub id: u16,
    pub bytes: Vec<u8>,
}

pub fn read_names(f: &Font) -> Vec<NameRecord> {
    let d = f.get(b"name").unwrap_or(&[]);
    let n = u16_at(d, 2) as usize;
    let storage = u16_at(d, 4) as usize;
    (0..n)
        .filter_map(|i| {
            let r = 6 + 12 * i;
            let (len, off) = (u16_at(d, r + 8) as usize, u16_at(d, r + 10) as usize);
            Some(NameRecord {
                platform: u16_at(d, r),
                encoding: u16_at(d, r + 2),
                language: u16_at(d, r + 4),
                id: u16_at(d, r + 6),
                bytes: d.get(storage + off..storage + off + len)?.to_vec(),
            })
        })
        .collect()
}

/// A Windows (3,1) English name string, if the font has it.
pub fn name_string(f: &Font, id: u16) -> Option<String> {
    let recs = read_names(f);
    let r = recs
        .iter()
        .find(|r| r.platform == 3 && r.id == id && r.language == 0x409)
        .or_else(|| recs.iter().find(|r| r.platform == 3 && r.id == id))?;
    let units: Vec<u16> = r.bytes.chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
    Some(String::from_utf16_lossy(&units))
}

pub fn utf16be(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect()
}

pub fn write_names(f: &mut Font, recs: &[NameRecord]) {
    let mut recs = recs.to_vec();
    recs.sort_by_key(|r| (r.platform, r.encoding, r.language, r.id));
    let mut out = Vec::new();
    let storage = 6 + 12 * recs.len();
    for v in [0u16, recs.len() as u16, storage as u16] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut strings: Vec<u8> = Vec::new();
    for r in &recs {
        for v in [r.platform, r.encoding, r.language, r.id, r.bytes.len() as u16, strings.len() as u16] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        strings.extend_from_slice(&r.bytes);
    }
    out.extend_from_slice(&strings);
    f.tables.insert(*b"name", out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmap_round_trip() {
        let mut map = BTreeMap::new();
        for (i, c) in [0x23u32, 0x2a, 0x30, 0x31, 0x32, 0x2764, 0x1F600, 0x1F601, 0x1F602, 0xE0067].iter().enumerate() {
            map.insert(*c, (i as u16) * 3 + 1);
        }
        map.insert(0x40, 200);
        map.insert(0x41, 201);
        let mut f = Font::default();
        f.tables.insert(*b"maxp", vec![0, 0, 0x50, 0, 1, 0]);
        write_cmap(&mut f, &map, None);
        assert_eq!(read_cmap(&f), map);
        // format 4 alone (drop the format 12 subtable) must give back the BMP part
        let d = f.tables[b"cmap"].clone();
        let off = u32_at(&d, 4 + 4) as usize;
        let len = u16_at(&d, off + 2) as usize;
        let mut only4 = vec![0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12];
        only4.extend_from_slice(&d[off..off + len]);
        f.tables.insert(*b"cmap", only4);
        let bmp: BTreeMap<u32, u16> = map.iter().filter(|(c, _)| **c < 0x10000).map(|(c, g)| (*c, *g)).collect();
        assert_eq!(read_cmap(&f), bmp);
    }

    #[test]
    fn simple_glyph_round_trip() {
        let g = Glyph::Simple { ends: vec![3, 6], points: vec![(0, 0, true), (300, 0, true), (300, 700, false), (-20, 1400, true), (5, 5, true), (5, 600, true), (900, 5, false)] };
        let bytes = encode_glyph(&g, (0, 0, 0, 0));
        match decode_glyph(&bytes).unwrap() {
            Glyph::Simple { ends, points } => {
                assert_eq!(ends, vec![3, 6]);
                assert_eq!(points.len(), 7);
                assert_eq!(points[3], (-20, 1400, true));
                assert_eq!(points[6], (900, 5, false));
            }
            _ => panic!("not simple"),
        }
        assert_eq!(glyph_bbox(&bytes), (-20, 0, 900, 1400));
    }

    #[test]
    fn names_round_trip() {
        let mut f = Font::default();
        write_names(&mut f, &[NameRecord { platform: 3, encoding: 1, language: 0x409, id: 1, bytes: utf16be("Segoe UI Emoji") }]);
        assert_eq!(name_string(&f, 1).as_deref(), Some("Segoe UI Emoji"));
    }
}
