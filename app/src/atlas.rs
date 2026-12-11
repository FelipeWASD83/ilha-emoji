//! The "Now" preview as pictures. Drawing Segoe UI Emoji (COLRv1 with gradients) through Direct2D keeps about 1 MB per
//! glyph in the process for good (measured: neither ID2D1Device::ClearResources, a new device context nor a new
//! DirectWrite factory gives it back). So a short-lived copy of the exe (`--atlas <file>`) draws those emoji once
//! and exits, and the window shows the pictures: ~45 MB less in the window process.

use crate::gfx::{Face, Gfx, R, T};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

/// Emoji size in the pictures (px): the big row and the grid. Bigger on screen is drawn scaled up.
pub const BIG_PX: u32 = 160;
pub const GRID_PX: u32 = 72;

pub fn cell(px: u32) -> u32 {
    px * 3 / 2
}

/// Premultiplied BGRA pictures, one per emoji, in the order of the lists.
pub struct Pictures {
    pub big: Vec<Vec<u8>>,
    pub grid: Vec<Vec<u8>>,
}

pub fn render(g: &Gfx, big: &[&str], grid: &[&str]) -> Option<Pictures> {
    let face = Face::System(crate::merge::FAMILY);
    let one = |e: &str, px: u32| -> Option<Vec<u8>> {
        let c = cell(px);
        let target = g.offscreen_px(c, c).ok()?;
        unsafe {
            g.dc.SetTarget(&target);
            g.dc.BeginDraw();
            g.dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }
        g.text(e, &T::emoji(face, px as f32), R::new(0.0, 0.0, c as f32, c as f32));
        unsafe {
            g.dc.EndDraw(None, None).ok()?;
            g.dc.SetTarget(None);
        }
        g.read_premul(&target, c, c).ok()
    };
    let big = big.iter().map(|e| one(e, BIG_PX)).collect::<Option<Vec<_>>>()?;
    let grid = grid.iter().map(|e| one(e, GRID_PX)).collect::<Option<Vec<_>>>()?;
    Some(Pictures { big, grid })
}

fn save(p: &Pictures) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(p.big.len() as u32).to_le_bytes());
    out.extend_from_slice(&(p.grid.len() as u32).to_le_bytes());
    for v in p.big.iter().chain(&p.grid) {
        out.extend_from_slice(v);
    }
    out
}

pub fn load(data: &[u8]) -> Option<Pictures> {
    let nb = u32::from_le_bytes(data.get(0..4)?.try_into().ok()?) as usize;
    let ng = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize;
    let (bs, gs) = ((cell(BIG_PX) * cell(BIG_PX) * 4) as usize, (cell(GRID_PX) * cell(GRID_PX) * 4) as usize);
    if data.len() != 8 + nb * bs + ng * gs {
        return None;
    }
    let mut at = 8;
    let mut take = |n: usize| {
        let v = data[at..at + n].to_vec();
        at += n;
        v
    };
    let big = (0..nb).map(|_| take(bs)).collect();
    let grid = (0..ng).map(|_| take(gs)).collect();
    Some(Pictures { big, grid })
}

/// `--atlas <file>`: the helper side.
pub fn main(args: &[String]) -> i32 {
    let Some(out) = args.first() else { return 2 };
    let Ok(g) = Gfx::new() else { return 1 };
    match render(&g, crate::ui::BIG, crate::ui::GRID) {
        Some(p) => {
            if std::fs::write(out, save(&p)).is_ok() {
                0
            } else {
                1
            }
        }
        None => 1,
    }
}

/// The window side: runs the helper and reads its pictures (None if anything fails; the card then draws live).
pub fn from_helper() -> Option<Pictures> {
    let exe = std::env::current_exe().ok()?;
    let file = std::env::temp_dir().join(format!("ilha-emoji-atlas-{}.bin", std::process::id()));
    use std::os::windows::process::CommandExt;
    let ok = std::process::Command::new(exe).arg("--atlas").arg(&file).creation_flags(0x0800_0000).status().ok()?.success();
    let data = std::fs::read(&file).ok();
    let _ = std::fs::remove_file(&file);
    if !ok {
        return None;
    }
    load(&data?)
}

/// Pictures as Direct2D bitmaps of the window's device, already at the size they are shown (drawn 1:1, no filter:
/// Direct2D's good filters cost ~20 to 30 MB of shader code on WARP, the cheap one is jagged).
pub struct Bitmaps {
    pub big_cell: u32,
    pub grid_cell: u32,
    pub big: Vec<ID2D1Bitmap1>,
    pub grid: Vec<ID2D1Bitmap1>,
}

/// Square premultiplied BGRA `s` x `s` to `d` x `d`: area average when shrinking, bilinear when growing.
pub fn resample(src: &[u8], s: u32, d: u32) -> Vec<u8> {
    let (s, d) = (s as usize, d.max(1) as usize);
    if s == d {
        return src.to_vec();
    }
    let k = s as f32 / d as f32;
    let mut out = vec![0u8; d * d * 4];
    let px = |x: usize, y: usize, c: usize| src[(y * s + x) * 4 + c] as f32;
    for dy in 0..d {
        for dx in 0..d {
            let mut acc = [0f32; 4];
            if k > 1.0 {
                // the source area this pixel covers, partial pixels weighted
                let (x0, x1, y0, y1) = (dx as f32 * k, (dx + 1) as f32 * k, dy as f32 * k, (dy + 1) as f32 * k);
                let mut wsum = 0.0;
                let mut sy = y0.floor() as usize;
                while (sy as f32) < y1 && sy < s {
                    let wy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
                    let mut sx = x0.floor() as usize;
                    while (sx as f32) < x1 && sx < s {
                        let w = wy * (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                        for (c, a) in acc.iter_mut().enumerate() {
                            *a += px(sx, sy, c) * w;
                        }
                        wsum += w;
                        sx += 1;
                    }
                    sy += 1;
                }
                for a in acc.iter_mut() {
                    *a /= wsum.max(1e-6);
                }
            } else {
                let fx = ((dx as f32 + 0.5) * k - 0.5).clamp(0.0, (s - 1) as f32);
                let fy = ((dy as f32 + 0.5) * k - 0.5).clamp(0.0, (s - 1) as f32);
                let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(s - 1), (y0 + 1).min(s - 1));
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                for (c, a) in acc.iter_mut().enumerate() {
                    let top = px(x0, y0, c) * (1.0 - tx) + px(x1, y0, c) * tx;
                    let bot = px(x0, y1, c) * (1.0 - tx) + px(x1, y1, c) * tx;
                    *a = top * (1.0 - ty) + bot * ty;
                }
            }
            let o = (dy * d + dx) * 4;
            for c in 0..4 {
                out[o + c] = acc[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

pub fn bitmaps(g: &Gfx, p: &Pictures, big_cell: u32, grid_cell: u32) -> Option<Bitmaps> {
    let make = |v: &Vec<u8>, px: u32, to: u32| -> Option<ID2D1Bitmap1> {
        let data = resample(v, cell(px), to);
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0 * g.scale,
            dpiY: 96.0 * g.scale,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        unsafe { g.dc.CreateBitmap(D2D_SIZE_U { width: to, height: to }, Some(data.as_ptr() as *const _), to * 4, &props).ok() }
    };
    Some(Bitmaps {
        big_cell,
        grid_cell,
        big: p.big.iter().map(|v| make(v, BIG_PX, big_cell)).collect::<Option<Vec<_>>>()?,
        grid: p.grid.iter().map(|v| make(v, GRID_PX, grid_cell)).collect::<Option<Vec<_>>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::resample;

    #[test]
    fn resample_keeps_flat_colour() {
        let src: Vec<u8> = std::iter::repeat([10u8, 20, 30, 255]).take(9 * 9).flatten().collect();
        for d in [4, 9, 13] {
            let out = resample(&src, 9, d);
            assert_eq!(out.len(), (d * d * 4) as usize);
            assert!(out.chunks(4).all(|p| p == [10, 20, 30, 255]));
        }
    }
}
