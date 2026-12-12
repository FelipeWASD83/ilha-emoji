//! `--screenshot <folder> [--lang pt|en] [--size 3440x1440] [--scale 1] [--import font.ttf] [--now-font font.ttf]
//! [--name file.png]`:
//! draws the window's frame off-screen, with the real state (read only), and saves a PNG. No window opens and nothing
//! in Windows changes.

use crate::gfx::Gfx;
use crate::i18n::Lang;
use crate::ui::App;
use std::path::PathBuf;

pub fn main(args: &[String]) -> i32 {
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let Some(dir) = args.first().map(PathBuf::from) else { return 2 };
    let lang = get("--lang").and_then(|l| Lang::parse(&l));
    let (w, h) = get("--size").and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))).unwrap_or((3440, 1440));
    let scale: f32 = get("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let mut g = match Gfx::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    g.set_scale(scale);
    let mut app = App::new(g, lang);
    if let Some(p) = get("--now-font") {
        let font = std::fs::read(&p).ok().and_then(|d| crate::fontinfo::load_mem(&app.g.dw, &d).ok());
        let Some(font) = font else {
            eprintln!("--now-font: could not read {p}");
            return 1;
        };
        app.now_font = Some(font);
    }
    if let Some(p) = get("--import") {
        app.imported_file(Some(PathBuf::from(p)));
    }
    app.atlas_here();
    app.w = w as f32 / scale;
    app.h = h as f32 / scale;
    let Ok(target) = app.g.offscreen(w, h) else { return 1 };
    unsafe {
        app.g.dc.SetTarget(&target);
        app.g.dc.BeginDraw();
    }
    app.paint();
    unsafe {
        if let Err(e) = app.g.dc.EndDraw(None, None) {
            eprintln!("{e}");
            return 1;
        }
        app.g.dc.SetTarget(None);
    }
    let Ok(rgba) = app.g.read_rgba(&target, w, h) else { return 1 };
    let _ = std::fs::create_dir_all(&dir);
    let name = get("--name").unwrap_or_else(|| format!("app-{}-{w}x{h}.png", app.lang.code()));
    let path = dir.join(name);
    let Ok(file) = std::fs::File::create(&path) else { return 1 };
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let ok = enc.write_header().and_then(|mut wr| wr.write_image_data(&rgba)).is_ok();
    if ok { 0 } else { 1 }
}
