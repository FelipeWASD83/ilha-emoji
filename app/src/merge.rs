//! Builds the font that goes into Windows: the chosen emoji font (Twemoji, or one the person imported) with what
//! it lacks taken from the PC's own Segoe UI Emoji, renamed to "Segoe UI Emoji".
//!
//! The original Segoe UI Emoji never leaves the PC and is never changed: this reads it and copies glyphs into a
//! new file. What gets copied:
//! - code points Segoe UI Emoji maps that the chosen font does not (today: ~600 monochrome symbols and letters);
//!   a colour emoji is copied with its COLRv0 layers, so an emoji newer than the chosen font still shows in colour;
//! - outlines for code points the chosen font maps to an empty, colourless glyph (the ligature components that
//!   nanoemoji leaves blank, like # and the digits of keycaps): the glyph keeps its id, so ligatures keep working.
//! Sequences (ZWJ, flags) the chosen font lacks are not copied: their parts show one by one, never a box.

use crate::sfnt::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const FAMILY: &str = "Segoe UI Emoji";

#[derive(Debug, Default, Clone)]
#[allow(dead_code)] // read through Debug (build-font prints it)
pub struct Report {
    pub copied_mono: usize,
    pub copied_color: usize,
    pub filled: usize,
    pub color_skipped: usize,
    pub source_glyphs: usize,
    pub result_glyphs: usize,
}

struct Colr {
    v0: BTreeMap<u16, Vec<(u16, u16)>>,
    v1_bases: BTreeSet<u16>,
}

fn read_colr(f: &Font) -> Option<Colr> {
    let d = f.get(b"COLR")?;
    let version = u16_at(d, 0);
    let nb = u16_at(d, 2) as usize;
    let bo = u32_at(d, 4) as usize;
    let lo = u32_at(d, 8) as usize;
    let mut v0 = BTreeMap::new();
    for i in 0..nb {
        let r = bo + 6 * i;
        let (g, first, n) = (u16_at(d, r), u16_at(d, r + 2) as usize, u16_at(d, r + 4) as usize);
        let layers = (first..first + n).map(|k| (u16_at(d, lo + 4 * k), u16_at(d, lo + 4 * k + 2))).collect();
        v0.insert(g, layers);
    }
    let mut v1_bases = BTreeSet::new();
    if version >= 1 {
        let blo = u32_at(d, 14) as usize;
        if blo != 0 {
            let n = u32_at(d, blo) as usize;
            for i in 0..n {
                v1_bases.insert(u16_at(d, blo + 4 + 6 * i));
            }
        }
    }
    Some(Colr { v0, v1_bases })
}

/// COLR with the v0 arrays replaced by `v0`, everything of v1 kept: the v1 data block is moved as one piece and the
/// header offsets follow it (the offsets inside it are relative to its own subtables, so they stay right).
fn write_colr(orig: Option<&[u8]>, v0: &BTreeMap<u16, Vec<(u16, u16)>>) -> Vec<u8> {
    let version = orig.map(|d| u16_at(d, 0)).unwrap_or(0);
    let header = if version >= 1 { 34 } else { 14 };
    let mut out = vec![0u8; header];
    put_u16(&mut out, 0, version);
    let nb = v0.len();
    let nl: usize = v0.values().map(|l| l.len()).sum();
    put_u16(&mut out, 2, nb as u16);
    put_u32(&mut out, 4, if nb > 0 { header as u32 } else { 0 });
    put_u32(&mut out, 8, if nl > 0 { (header + 6 * nb) as u32 } else { 0 });
    put_u16(&mut out, 12, nl as u16);
    let mut first = 0usize;
    let mut layers = Vec::new();
    for (g, l) in v0 {
        out.extend_from_slice(&g.to_be_bytes());
        out.extend_from_slice(&(first as u16).to_be_bytes());
        out.extend_from_slice(&(l.len() as u16).to_be_bytes());
        first += l.len();
        layers.extend(l.iter().copied());
    }
    for (g, p) in layers {
        out.extend_from_slice(&g.to_be_bytes());
        out.extend_from_slice(&p.to_be_bytes());
    }
    if let (Some(d), true) = (orig, version >= 1) {
        let offs: Vec<(usize, u32)> = (0..5).map(|i| (14 + 4 * i, u32_at(d, 14 + 4 * i))).collect();
        let min = offs.iter().map(|(_, o)| *o).filter(|o| *o != 0).min();
        if let Some(min) = min {
            while out.len() % 4 != 0 {
                out.push(0);
            }
            let base = out.len() as u32;
            out.extend_from_slice(&d[min as usize..]);
            for (at, o) in offs {
                if o != 0 {
                    put_u32(&mut out, at, o - min + base);
                }
            }
        }
    }
    out
}

struct Cpal {
    colors: Vec<[u8; 4]>,
}

/// Only a CPAL with one palette can take new colours (it is what Twemoji and Segoe UI Emoji have).
fn read_cpal(f: &Font) -> Option<Cpal> {
    let d = f.get(b"CPAL")?;
    let (n, palettes, off) = (u16_at(d, 2) as usize, u16_at(d, 4), u32_at(d, 8) as usize);
    let first = u16_at(d, 12) as usize;
    if palettes != 1 {
        return None;
    }
    if u16_at(d, 0) >= 1 {
        // labels sized by numPaletteEntries would go out of step
        let at = 12 + 2 * palettes as usize;
        if (0..3).any(|i| u32_at(d, at + 4 * i) != 0) {
            return None;
        }
    }
    let colors = (0..n).map(|i| {
        let o = off + 4 * (first + i);
        [d[o], d[o + 1], d[o + 2], d[o + 3]]
    });
    Some(Cpal { colors: colors.collect() })
}

fn write_cpal(c: &Cpal) -> Vec<u8> {
    let mut out = Vec::new();
    let n = c.colors.len() as u16;
    for v in [0u16, n, 1, n] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(&14u32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    for col in &c.colors {
        out.extend_from_slice(col);
    }
    out
}

/// Joiners and selectors: they never take room (shapers drop them), whatever width a font gives them.
fn zero_width(c: u32) -> bool {
    matches!(c, 0x200D | 0xFE0E | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F)
}

fn glyph_is_empty(d: &[u8]) -> bool {
    d.len() < 10 || i16_at(d, 0) == 0
}

struct Copier<'a> {
    src: &'a [Vec<u8>],
    src_hmtx: &'a [(u16, i16)],
    scale: f64,
    glyphs: &'a mut Vec<Vec<u8>>,
    hmtx: &'a mut Vec<(u16, i16)>,
    done: HashMap<u16, u16>,
}

impl Copier<'_> {
    fn s(&self, v: i32) -> i32 {
        (v as f64 * self.scale).round() as i32
    }

    /// The glyph re-encoded for the destination: scaled, without hinting, components renumbered.
    fn convert(&mut self, gid: u16) -> Vec<u8> {
        let raw = self.src.get(gid as usize).cloned().unwrap_or_default();
        if glyph_is_empty(&raw) {
            return Vec::new();
        }
        match decode_glyph(&raw) {
            Ok(Glyph::Simple { ends, points }) => {
                let points = points.into_iter().map(|(x, y, on)| (self.s(x), self.s(y), on)).collect();
                encode_glyph(&Glyph::Simple { ends, points }, (0, 0, 0, 0))
            }
            Ok(Glyph::Composite { mut comps }) => {
                let (x0, y0, x1, y1) = glyph_bbox(&raw);
                for c in comps.iter_mut() {
                    c.glyph = self.copy(c.glyph);
                    if c.flags & 0x0002 != 0 {
                        c.arg1 = self.s(c.arg1);
                        c.arg2 = self.s(c.arg2);
                    }
                }
                let b = |v: i16| self.s(v as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                encode_glyph(&Glyph::Composite { comps }, (b(x0), b(y0), b(x1), b(y1)))
            }
            _ => Vec::new(),
        }
    }

    /// Copies a source glyph as a new destination glyph (once), returning its id.
    fn copy(&mut self, gid: u16) -> u16 {
        if let Some(g) = self.done.get(&gid) {
            return *g;
        }
        let new = self.glyphs.len() as u16;
        self.done.insert(gid, new);
        self.glyphs.push(Vec::new());
        self.hmtx.push((0, 0));
        let data = self.convert(gid);
        let (adv, lsb) = self.src_hmtx.get(gid as usize).copied().unwrap_or((0, 0));
        self.glyphs[new as usize] = data;
        self.hmtx[new as usize] = (self.s(adv as i32).max(0) as u16, self.s(lsb as i32) as i16);
        new
    }

    /// Puts the source glyph's outline and metrics into an existing destination glyph.
    fn fill(&mut self, dst: u16, gid: u16) {
        let data = self.convert(gid);
        let (adv, lsb) = self.src_hmtx.get(gid as usize).copied().unwrap_or((0, 0));
        self.glyphs[dst as usize] = data;
        self.hmtx[dst as usize] = (self.s(adv as i32).max(0) as u16, self.s(lsb as i32) as i16);
    }
}

/// Colour data of the destination font that isn't COLR (bitmaps, SVG): its empty glyphs may well be drawn.
fn has_other_color(f: &Font) -> bool {
    [b"CBDT", b"sbix", b"SVG "].iter().any(|t| f.has(t))
}

/// Merges `fallback` (the PC's Segoe UI Emoji) into `font` and renames it. `font` must have TrueType outlines
/// for the merge; a CFF font is only renamed.
pub fn build(font: &Font, fallback: Option<&Font>) -> Result<(Font, Report), String> {
    let mut out = font.clone();
    let mut rep = Report { source_glyphs: font.num_glyphs(), ..Default::default() };
    if let (Some(fb), true) = (fallback, font.is_truetype()) {
        if fb.is_truetype() {
            merge(&mut out, fb, &mut rep)?;
        }
    }
    rename(&mut out);
    // glyph names would not match the new glyph count; format 3 carries none
    if let Some(p) = out.tables.get_mut(b"post") {
        if p.len() >= 32 {
            p.truncate(32);
            put_u32(p, 0, 0x0003_0000);
        }
    }
    for t in [b"DSIG", b"hdmx", b"LTSH", b"VDMX", b"vhea", b"vmtx"] {
        out.tables.remove(t);
    }
    rep.result_glyphs = out.num_glyphs();
    Ok((out, rep))
}

fn merge(out: &mut Font, fb: &Font, rep: &mut Report) -> Result<(), String> {
    let mut glyphs = read_glyphs(out)?;
    let mut hmtx = read_hmtx(out);
    let mut cmap = read_cmap(out);
    let src_glyphs = read_glyphs(fb)?;
    let src_hmtx = read_hmtx(fb);
    let src_cmap = read_cmap(fb);
    let src_colr = read_colr(fb);
    let mut colr = read_colr(out);
    let mut cpal = read_cpal(out);
    let src_cpal = read_cpal(fb);
    let other_color = has_other_color(out);
    // colour can be added only into a COLR font with one palette (or a font with no colour at all)
    let can_color = match (&colr, &cpal) {
        (Some(_), Some(_)) => true,
        (None, None) => !other_color,
        _ => false,
    };
    if colr.is_none() && can_color {
        colr = Some(Colr { v0: BTreeMap::new(), v1_bases: BTreeSet::new() });
        cpal = Some(Cpal { colors: Vec::new() });
    }
    let scale = out.upem() as f64 / fb.upem().max(1) as f64;
    let mut color_map: HashMap<u16, u16> = HashMap::new();
    let mut new_layers: Vec<(u16, Vec<(u16, u16)>)> = Vec::new();
    {
        let mut cp = Copier { src: &src_glyphs, src_hmtx: &src_hmtx, scale, glyphs: &mut glyphs, hmtx: &mut hmtx, done: HashMap::new() };
        let is_colored = |colr: &Option<Colr>, g: u16| colr.as_ref().is_some_and(|c| c.v0.contains_key(&g) || c.v1_bases.contains(&g));
        let mut layer_count: usize = colr.as_ref().map(|c| c.v0.values().map(|l| l.len()).sum()).unwrap_or(0);
        for (&c, &sg) in &src_cmap {
            let src_layers = src_colr.as_ref().and_then(|s| s.v0.get(&sg));
            match cmap.get(&c).copied() {
                Some(dg) => {
                    if is_colored(&colr, dg) || other_color {
                        continue;
                    }
                    let empty = glyph_is_empty(&cp.glyphs[dg as usize]);
                    if !empty || src_layers.is_some() {
                        continue;
                    }
                    if !glyph_is_empty(&src_glyphs[sg as usize]) {
                        cp.fill(dg, sg);
                        rep.filled += 1;
                    } else if !zero_width(c) {
                        // both blank (spaces): the width follows Segoe UI Emoji
                        let (adv, lsb) = src_hmtx.get(sg as usize).copied().unwrap_or((0, 0));
                        cp.hmtx[dg as usize] = (cp.s(adv as i32).max(0) as u16, cp.s(lsb as i32) as i16);
                    }
                }
                None => {
                    let ng = cp.copy(sg);
                    cmap.insert(c, ng);
                    match (src_layers, can_color, &src_cpal) {
                        (Some(layers), true, Some(scp)) if layer_count + layers.len() <= 0xFFFF => {
                            let mut l2 = Vec::with_capacity(layers.len());
                            for (lg, pi) in layers {
                                let g = cp.copy(*lg);
                                let p = if *pi == 0xFFFF {
                                    0xFFFF
                                } else {
                                    let col = scp.colors.get(*pi as usize).copied().unwrap_or([0, 0, 0, 255]);
                                    let pal = cpal.as_mut().unwrap();
                                    *color_map.entry(*pi).or_insert_with(|| {
                                        pal.colors.push(col);
                                        (pal.colors.len() - 1) as u16
                                    })
                                };
                                l2.push((g, p));
                            }
                            layer_count += l2.len();
                            new_layers.push((ng, l2));
                            rep.copied_color += 1;
                        }
                        (Some(_), _, _) => {
                            rep.color_skipped += 1;
                            rep.copied_mono += 1;
                        }
                        (None, _, _) => rep.copied_mono += 1,
                    }
                }
            }
        }
    }
    if glyphs.len() > 0xFFFF {
        return Err("the merged font would have more than 65535 glyphs".into());
    }
    if cpal.as_ref().is_some_and(|p| p.colors.len() > 0xFFFF) {
        return Err("the merged palette would have more than 65535 colours".into());
    }
    write_glyphs(out, &glyphs);
    write_hmtx(out, &hmtx);
    let uvs = read_cmap14(out);
    write_cmap(out, &cmap, uvs.as_deref());
    if !new_layers.is_empty() {
        let mut c = colr.unwrap();
        for (g, l) in new_layers {
            c.v0.insert(g, l);
        }
        let orig = out.get(b"COLR").map(|d| d.to_vec());
        out.tables.insert(*b"COLR", write_colr(orig.as_deref(), &c.v0));
        out.tables.insert(*b"CPAL", write_cpal(cpal.as_ref().unwrap()));
    }
    fix_maxp(out, fb);
    fix_os2(out, &cmap);
    Ok(())
}

/// maxp v1 limits: the larger of the two fonts (the copied glyphs come from the fallback). Instructions are gone
/// from copied glyphs, so the hinting limits of the destination stay.
fn fix_maxp(out: &mut Font, fb: &Font) {
    let Some(src) = fb.get(b"maxp").map(|d| d.to_vec()) else { return };
    let Some(m) = out.tables.get_mut(b"maxp") else { return };
    if m.len() < 32 || src.len() < 32 {
        return;
    }
    for o in [6usize, 8, 10, 12, 28, 30] {
        let v = u16_at(m, o).max(u16_at(&src, o));
        put_u16(m, o, v);
    }
    let depth = u16_at(m, 30).max(1);
    put_u16(m, 30, depth);
}

fn fix_os2(out: &mut Font, cmap: &BTreeMap<u32, u16>) {
    let Some(os2) = out.tables.get_mut(b"OS/2") else { return };
    if os2.len() < 68 {
        return;
    }
    let first = cmap.keys().next().copied().unwrap_or(0).min(0xFFFF);
    let last = cmap.keys().next_back().copied().unwrap_or(0).min(0xFFFF);
    put_u16(os2, 64, first as u16);
    put_u16(os2, 66, last as u16);
}

/// Renames the font to Segoe UI Emoji (Windows name records only; the Mac ones would disagree).
pub fn rename(f: &mut Font) {
    let original = name_string(f, 4).or_else(|| name_string(f, 1)).unwrap_or_default();
    let mut recs: Vec<NameRecord> = read_names(f)
        .into_iter()
        .filter(|r| r.platform == 3 && !matches!(r.id, 1 | 2 | 3 | 4 | 6 | 16 | 17 | 18 | 21 | 22 | 25))
        .collect();
    let ver = name_string(f, 5).unwrap_or_else(|| "Version 1.000".into());
    let uid = format!("{FAMILY} ({original}, Island Emoji)");
    for (id, text) in [(1u16, FAMILY), (2, "Regular"), (3, uid.as_str()), (4, FAMILY), (5, ver.as_str()), (6, "SegoeUIEmoji")] {
        recs.retain(|r| r.id != id);
        recs.push(NameRecord { platform: 3, encoding: 1, language: 0x409, id, bytes: utf16be(text) });
    }
    write_names(f, &recs);
    if let Some(os2) = f.tables.get_mut(b"OS/2") {
        if os2.len() >= 64 {
            put_u16(os2, 4, 400); // usWeightClass
            let sel = (u16_at(os2, 62) & !0x0061) | 0x0040;
            put_u16(os2, 62, sel); // fsSelection: REGULAR only
            put_u16(os2, 8, 0); // fsType: installable
        }
    }
    if let Some(h) = f.tables.get_mut(b"head") {
        put_u16(h, 44, 0); // macStyle
    }
}

/// Picks the face of a .ttc that is the emoji font: colour tables first, then the most emoji code points.
pub fn pick_face(data: &[u8]) -> Result<(Font, u32), String> {
    let n = face_count(data);
    let mut best: Option<(i64, Font, u32)> = None;
    for i in 0..n {
        let Ok(f) = Font::parse(data, i) else { continue };
        let emoji = read_cmap(&f).keys().filter(|c| (0x1F300..=0x1FAFF).contains(*c)).count() as i64;
        let color = [b"COLR", b"CBDT", b"sbix", b"SVG "].iter().any(|t| f.has(t)) as i64;
        let score = color * 1_000_000 + emoji;
        if best.as_ref().is_none_or(|(s, _, _)| score > *s) {
            best = Some((score, f, i));
        }
    }
    let (score, f, i) = best.ok_or("not a font file")?;
    if score < 1_000_000 {
        return Err("this font has no colour emoji (no COLR, CBDT, sbix or SVG table)".into());
    }
    Ok((f, i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colr_rewrite_keeps_v1_block() {
        // v1 header + one v0 base + one layer + a fake 8-byte BaseGlyphList at offset 48
        let mut d = vec![0u8; 34];
        put_u16(&mut d, 0, 1);
        put_u16(&mut d, 2, 1);
        put_u32(&mut d, 4, 34);
        put_u32(&mut d, 8, 40);
        put_u16(&mut d, 12, 1);
        put_u32(&mut d, 14, 44);
        d.extend_from_slice(&[0, 5, 0, 0, 0, 1]); // base gid 5
        d.extend_from_slice(&[0, 7, 0, 2]); // layer gid 7, palette 2
        d.extend_from_slice(&[0, 0, 0, 1, 0, 5, 0, 0]); // BaseGlyphList: count 1, gid 5 ...
        let mut f = Font::default();
        f.tables.insert(*b"COLR", d.clone());
        let mut c = read_colr(&f).unwrap();
        assert_eq!(c.v0[&5], vec![(7, 2)]);
        assert!(c.v1_bases.contains(&5));
        c.v0.insert(9, vec![(10, 3), (11, 0xFFFF)]);
        let out = write_colr(Some(&d), &c.v0);
        f.tables.insert(*b"COLR", out);
        let c2 = read_colr(&f).unwrap();
        assert_eq!(c2.v0.len(), 2);
        assert_eq!(c2.v0[&9], vec![(10, 3), (11, 0xFFFF)]);
        assert!(c2.v1_bases.contains(&5));
    }
}
