//! Drawing: Direct2D and DirectWrite on a WARP (software) Direct3D device, which keeps the video driver out of the
//! process (a few dozen MB less). The window draws into a flip swap chain; screenshots draw the same frame into an
//! off-screen bitmap. Everything is in DIP; the device context's DPI maps it to pixels.

use crate::fontinfo::{self, MemFont};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows_core::{Interface, HSTRING};
use windows_numerics::Vector2;

// ------------------------------------------------------------------ geometry and colour

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> R {
        R { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub fn inset(&self, dx: f32, dy: f32) -> R {
        R::new(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    fn d2(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C(pub f32, pub f32, pub f32, pub f32);

impl C {
    pub const fn hex(v: u32) -> C {
        C(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
    }
    pub const fn a(self, a: f32) -> C {
        C(self.0, self.1, self.2, a)
    }
    fn d2(&self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 }
    }
    fn svg(&self) -> String {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", b(self.0), b(self.1), b(self.2))
    }
}

/// Black, like the island and the Desktop Glow.
pub mod pal {
    use super::C;
    pub const BG: C = C::hex(0x09090a);
    pub const CARD: C = C::hex(0x141416);
    pub const CARD_2: C = C::hex(0x1c1c1f);
    pub const RAISED: C = C::hex(0x26262a);
    pub const LINE: C = C(1.0, 1.0, 1.0, 0.08);
    pub const LINE_2: C = C(1.0, 1.0, 1.0, 0.16);
    pub const TEXT: C = C::hex(0xf4f4f5);
    pub const TEXT_2: C = C::hex(0xb9b9bf);
    pub const TEXT_3: C = C::hex(0x8b8b93);
    pub const GREEN: C = C::hex(0x4ade80);
    pub const AMBER: C = C::hex(0xfbbf24);
    pub const RED: C = C::hex(0xf87171);
    pub const GRAY: C = C::hex(0x9ca3af);
    pub const BLACK: C = C(0.0, 0.0, 0.0, 1.0);
}

// ------------------------------------------------------------------ text

pub const UI_FONT: &str = "Segoe UI Variable Text";
pub const UI_DISPLAY: &str = "Segoe UI Variable Display";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
}

#[derive(Clone, Copy)]
pub enum Face<'a> {
    /// a family of the system collection
    System(&'a str),
    /// the font loaded from memory
    Mem(&'a MemFont),
}

#[derive(Clone, Copy)]
pub struct T<'a> {
    pub face: Face<'a>,
    pub size: f32,
    pub weight: i32,
    pub color: C,
    pub align: Align,
    pub wrap: bool,
    /// vertical centring in the box (single line); wrapped text starts at the top
    pub middle: bool,
}

impl<'a> T<'a> {
    pub fn ui(size: f32, weight: i32, color: C) -> T<'a> {
        T { face: Face::System(UI_FONT), size, weight, color, align: Align::Left, wrap: false, middle: true }
    }
    pub fn display(size: f32, weight: i32, color: C) -> T<'a> {
        T { face: Face::System(UI_DISPLAY), ..T::ui(size, weight, color) }
    }
    pub fn emoji(face: Face<'a>, size: f32) -> T<'a> {
        T { face, size, weight: 400, color: pal::TEXT, align: Align::Center, wrap: false, middle: true }
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self.middle = false;
        self
    }
}

// ------------------------------------------------------------------ icons

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Logo,
    Shield,
    Min,
    Max,
    Close,
    Folder,
}

impl Icon {
    fn svg(self) -> (&'static str, &'static str, bool) {
        // (viewBox, inner, filled)
        match self {
            Icon::Logo => ("0 0 24 24", r#"<circle cx="12" cy="12" r="9.5"/><path d="M8.2 14.2a4.6 4.6 0 0 0 7.6 0"/><path d="M9 9.6v.6M15 9.6v.6"/>"#, false),
            Icon::Shield => ("0 0 24 24", r#"<path d="M12 3 5 5.8v5.4c0 4.4 3 8.2 7 9.8 4-1.6 7-5.4 7-9.8V5.8Z"/><path d="M12 3v18"/>"#, false),
            Icon::Min => ("0 0 12 12", r#"<path d="M1.5 6h9"/>"#, false),
            Icon::Max => ("0 0 12 12", r#"<rect x="1.8" y="1.8" width="8.4" height="8.4" rx="1.2"/>"#, false),
            Icon::Close => ("0 0 12 12", r#"<path d="M2 2l8 8M10 2l-8 8"/>"#, false),
            Icon::Folder => ("0 0 24 24", r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z"/>"#, false),
        }
    }
}

// ------------------------------------------------------------------ the device

pub struct Gfx {
    pub d3d: ID3D11Device,
    pub dc: ID2D1DeviceContext5,
    pub dw: IDWriteFactory7,
    dwb: IDWriteFactory,
    pub scale: f32,
}

impl Gfx {
    pub fn new() -> windows_core::Result<Gfx> {
        unsafe {
            let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
            let mut dev = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&levels), D3D11_SDK_VERSION, Some(&mut dev), None, None)?;
            let d3d = dev.ok_or_else(|| windows_core::Error::from(E_FAIL))?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            let dc: ID2D1DeviceContext5 = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?.cast()?;
            let dw = fontinfo::factory()?;
            let dwb: IDWriteFactory = dw.cast()?;
            Ok(Gfx { d3d, dc, dw, dwb, scale: 1.0 })
        }
    }

    pub fn set_scale(&mut self, s: f32) {
        self.scale = s;
        unsafe { self.dc.SetDpi(96.0 * s, 96.0 * s) };
    }

    fn format(&self, t: &T) -> Option<IDWriteTextFormat> {
        let (family, coll) = match t.face {
            Face::System(f) => (f.to_string(), None),
            Face::Mem(m) => (m.family.clone(), m.coll.cast::<IDWriteFontCollection>().ok()),
        };
        unsafe {
            let f = self
                .dwb
                .CreateTextFormat(&HSTRING::from(family), coll.as_ref(), DWRITE_FONT_WEIGHT(t.weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, t.size, &HSTRING::from("pt-br"))
                .ok()?;
            Some(f)
        }
    }

    pub fn layout(&self, s: &str, t: &T, w: f32, h: f32) -> Option<IDWriteTextLayout> {
        let f = self.format(t)?;
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let l = self.dwb.CreateTextLayout(&wide, &f, w.max(0.0), h.max(0.0)).ok()?;
            let _ = l.SetTextAlignment(match t.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            });
            let _ = l.SetParagraphAlignment(if t.middle { DWRITE_PARAGRAPH_ALIGNMENT_CENTER } else { DWRITE_PARAGRAPH_ALIGNMENT_NEAR });
            let _ = l.SetWordWrapping(if t.wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            Some(l)
        }
    }

    /// Width and height of `s` (wrapped at `max_w` when `t.wrap`).
    pub fn measure(&self, s: &str, t: &T, max_w: f32) -> (f32, f32) {
        let Some(l) = self.layout(s, t, if t.wrap { max_w } else { 100_000.0 }, 100_000.0) else { return (0.0, 0.0) };
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = l.GetMetrics(&mut m);
        }
        (m.widthIncludingTrailingWhitespace, m.height)
    }

    // ------------------------------------------------------------ painting

    fn brush(&self, c: C) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&c.d2(), None).ok() }
    }

    pub fn clear(&self, c: C) {
        unsafe { self.dc.Clear(Some(&c.d2())) }
    }

    pub fn fill(&self, r: R, c: C) {
        if let Some(b) = self.brush(c) {
            unsafe { self.dc.FillRectangle(&r.d2(), &b) }
        }
    }

    pub fn rrect(&self, r: R, rad: f32, c: C) {
        let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
        if let Some(b) = self.brush(c) {
            unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, &b) }
        }
    }

    /// A border inside `r`.
    pub fn stroke(&self, r: R, rad: f32, c: C, w: f32) {
        let r = r.inset(w / 2.0, w / 2.0);
        let rad = (rad - w / 2.0).max(0.0).min(r.w / 2.0).min(r.h / 2.0);
        if let Some(b) = self.brush(c) {
            unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, &b, w, None) }
        }
    }

    pub fn circle(&self, cx: f32, cy: f32, rad: f32, c: C) {
        if let Some(b) = self.brush(c) {
            let e = D2D1_ELLIPSE { point: Vector2::new(cx, cy), radiusX: rad, radiusY: rad };
            unsafe { self.dc.FillEllipse(&e, &b) }
        }
    }

    /// Text in `r`, colour fonts on (emoji are drawn in colour, COLRv1 included).
    pub fn text(&self, s: &str, t: &T, r: R) {
        let (Some(l), Some(b)) = (self.layout(s, t, r.w, r.h), self.brush(t.color)) else { return };
        unsafe {
            ID2D1RenderTarget::DrawTextLayout(&self.dc, Vector2::new(r.x, r.y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }

    /// Text in the style `t` whose emoji (and the characters that join them) are drawn with `emoji`.
    pub fn text_with_emoji(&self, s: &str, t: &T, emoji: Face, r: R) {
        let (Some(l), Some(b)) = (self.layout(s, t, r.w, r.h), self.brush(t.color)) else { return };
        let (family, coll) = match emoji {
            Face::System(f) => (f.to_string(), None),
            Face::Mem(m) => (m.family.clone(), m.coll.cast::<IDWriteFontCollection>().ok()),
        };
        let fam = HSTRING::from(family);
        for (start, len) in emoji_ranges(s) {
            let range = DWRITE_TEXT_RANGE { startPosition: start, length: len };
            unsafe {
                let _ = l.SetFontFamilyName(&fam, range);
                if let Some(c) = &coll {
                    let _ = l.SetFontCollection(c, range);
                }
            }
        }
        unsafe {
            ID2D1RenderTarget::DrawTextLayout(&self.dc, Vector2::new(r.x, r.y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }

    pub fn icon(&self, icon: Icon, r: R, c: C, stroke: f32) {
        let (vb, inner, filled) = icon.svg();
        let attrs = if filled {
            format!(r#"fill="{}" fill-opacity="{}" stroke="none""#, c.svg(), c.3)
        } else {
            format!(r#"fill="none" stroke="{}" stroke-opacity="{}" stroke-width="{}" stroke-linejoin="round" stroke-linecap="round""#, c.svg(), c.3, stroke)
        };
        let xml = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}" width="{0}" height="{0}"><g {attrs}>{inner}</g></svg>"#, r.w);
        unsafe {
            let Some(stream) = windows::Win32::UI::Shell::SHCreateMemStream(Some(xml.as_bytes())) else { return };
            let Ok(doc) = self.dc.CreateSvgDocument(&stream, D2D_SIZE_F { width: r.w, height: r.h }) else { return };
            let mut old = windows_numerics::Matrix3x2::default();
            self.dc.GetTransform(&mut old);
            let m = windows_numerics::Matrix3x2::translation(r.x, r.y) * old;
            self.dc.SetTransform(&m);
            self.dc.DrawSvgDocument(&doc);
            self.dc.SetTransform(&old);
        }
    }

    /// A picture made at its on-screen size, centred in `r` on whole pixels (no filtering).
    pub fn bitmap_centered(&self, b: &ID2D1Bitmap1, r: R) {
        unsafe {
            let sz = b.GetPixelSize();
            let (w, h) = (sz.width as f32 / self.scale, sz.height as f32 / self.scale);
            let x = ((r.x + (r.w - w) / 2.0) * self.scale).round() / self.scale;
            let y = ((r.y + (r.h - h) / 2.0) * self.scale).round() / self.scale;
            let dest = R::new(x, y, w, h);
            self.dc.DrawBitmap(b, Some(&dest.d2()), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
        }
    }

    pub fn clip(&self, r: R) {
        unsafe { self.dc.PushAxisAlignedClip(&r.d2(), D2D1_ANTIALIAS_MODE_ALIASED) }
    }

    pub fn unclip(&self) {
        unsafe { self.dc.PopAxisAlignedClip() }
    }

    // ------------------------------------------------------------ targets

    /// A bitmap the device context can draw into, `wpx` x `hpx` pixels.
    pub fn offscreen(&self, wpx: u32, hpx: u32) -> windows_core::Result<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0 * self.scale,
            dpiY: 96.0 * self.scale,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: wpx, height: hpx }, None, 0, &props) }
    }

    /// A target bitmap measured in pixels (96 DPI), whatever the window's scale.
    pub fn offscreen_px(&self, wpx: u32, hpx: u32) -> windows_core::Result<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: wpx, height: hpx }, None, 0, &props) }
    }

    /// Reads a target bitmap back as it is: premultiplied BGRA, rows packed.
    pub fn read_premul(&self, bmp: &ID2D1Bitmap1, wpx: u32, hpx: u32) -> windows_core::Result<Vec<u8>> {
        self.read_with(bmp, wpx, hpx, |row, out| out.extend_from_slice(row))
    }

    /// Reads a target bitmap back as straight RGBA rows.
    pub fn read_rgba(&self, bmp: &ID2D1Bitmap1, wpx: u32, hpx: u32) -> windows_core::Result<Vec<u8>> {
        self.read_with(bmp, wpx, hpx, |row, out| {
            for px in row.chunks_exact(4) {
                let a = px[3];
                let un = |v: u8| if a == 0 { 0 } else { ((v as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
                out.extend_from_slice(&[un(px[2]), un(px[1]), un(px[0]), a]);
            }
        })
    }

    fn read_with(&self, bmp: &ID2D1Bitmap1, wpx: u32, hpx: u32, f: impl Fn(&[u8], &mut Vec<u8>)) -> windows_core::Result<Vec<u8>> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        unsafe {
            let cpu = self.dc.CreateBitmap(D2D_SIZE_U { width: wpx, height: hpx }, None, 0, &props)?;
            cpu.CopyFromBitmap(None, bmp, None)?;
            let m = cpu.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((wpx * hpx * 4) as usize);
            for y in 0..hpx as usize {
                let row = std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), wpx as usize * 4);
                f(row, &mut out);
            }
            cpu.Unmap()?;
            Ok(out)
        }
    }
}

/// The window's swap chain and the bitmap over its back buffer.
pub struct Surface {
    pub chain: IDXGISwapChain1,
    target: Option<ID2D1Bitmap1>,
}

impl Surface {
    pub fn new(g: &Gfx, hwnd: HWND, wpx: u32, hpx: u32) -> windows_core::Result<Surface> {
        unsafe {
            let dxgi: IDXGIDevice = g.d3d.cast()?;
            let adapter = dxgi.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: wpx.max(1),
                Height: hpx.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let chain = factory.CreateSwapChainForHwnd(&g.d3d, hwnd, &desc, None, None)?;
            let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            Ok(Surface { chain, target: None })
        }
    }

    pub fn resize(&mut self, g: &Gfx, wpx: u32, hpx: u32) {
        self.target = None;
        unsafe {
            g.dc.SetTarget(None);
            let _ = self.chain.ResizeBuffers(0, wpx.max(1), hpx.max(1), DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0));
        }
    }

    pub fn target(&mut self, g: &Gfx) -> Option<ID2D1Bitmap1> {
        if self.target.is_none() {
            unsafe {
                let surf: IDXGISurface = self.chain.GetBuffer(0).ok()?;
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                    dpiX: 96.0 * g.scale,
                    dpiY: 96.0 * g.scale,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    colorContext: std::mem::ManuallyDrop::new(None),
                };
                self.target = g.dc.CreateBitmapFromDxgiSurface(&surf, Some(&props)).ok();
            }
        }
        self.target.clone()
    }

    pub fn present(&self) {
        unsafe {
            let _ = self.chain.Present(1, DXGI_PRESENT(0));
        }
    }
}

/// UTF-16 ranges of `s` that are emoji: pictographs and symbols from U+2190 up, the joiners and selectors inside a
/// sequence, and a keycap base (#, *, 0-9) followed by FE0F or 20E3.
pub fn emoji_ranges(s: &str) -> Vec<(u32, u32)> {
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<(u32, u32)> = Vec::new();
    let mut pos = 0u32;
    for (i, &c) in chars.iter().enumerate() {
        let cp = c as u32;
        let next = chars.get(i + 1).map(|&n| n as u32);
        let is = cp >= 0x2190 && !(0x3000..0xFE00).contains(&cp) && cp != 0xFFFD
            || matches!(cp, 0x200D | 0x20E3 | 0xFE0F | 0xA9 | 0xAE | 0x203C | 0x2049 | 0x2122 | 0x2139)
            || (matches!(next, Some(0xFE0F | 0x20E3)) && (c.is_ascii_digit() || c == '#' || c == '*'));
        let n = c.len_utf16() as u32;
        if is {
            match out.last_mut() {
                Some((st, len)) if *st + *len == pos => *len += n,
                _ => out.push((pos, n)),
            }
        }
        pos += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::emoji_ranges;

    #[test]
    fn ranges() {
        assert_eq!(emoji_ranges("a 😂b"), vec![(2, 2)]);
        assert_eq!(emoji_ranges("👍🏽 #️⃣"), vec![(0, 4), (5, 3)]);
        assert_eq!(emoji_ranges("Olá, ç"), vec![]);
    }
}
