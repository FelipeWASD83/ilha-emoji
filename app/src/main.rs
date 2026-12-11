#![cfg_attr(not(test), windows_subsystem = "windows")]

mod atlas;
mod cli;
mod elevate;
mod fontinfo;
mod gfx;
mod i18n;
mod merge;
mod settings;
mod sfnt;
mod shot;
mod system;
mod ui;
mod update;
mod win;

use std::path::PathBuf;

/// Twemoji 17.0.3 as a COLRv1 + COLRv0 font named "Island Emoji" (built by font/build_font.py). The copy named
/// "Segoe UI Emoji" exists only on the person's PC, made by Apply.
pub const TWEMOJI: &[u8] = include_bytes!("../assets/IslandEmoji-Twemoji.ttf");

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = if args.is_empty() { &args[..] } else { &args[1..] };
    let code = match args.first().map(String::as_str) {
        Some("--elevated") => elevate::elevated_main(rest),
        Some(c @ ("status" | "apply" | "revert")) => cli::main(c, rest),
        Some("build-font") => build_font(rest),
        Some("--screenshot") => shot::main(rest),
        Some("--quit") => win::quit_running(),
        Some("--atlas") => atlas::main(rest),
        _ => {
            let lang = args.iter().position(|a| a == "--lang").and_then(|i| args.get(i + 1)).and_then(|l| i18n::Lang::parse(l));
            win::run(lang)
        }
    };
    std::process::exit(code);
}

/// build-font [--source <font>] [--fallback <font>] --out <file>: makes the file Apply would put in Windows,
/// without touching Windows (for tests).
fn build_font(args: &[String]) -> i32 {
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let Some(out) = get("--out").map(PathBuf::from) else { return 2 };
    let src = match get("--source") {
        Some(p) => std::fs::read(p).map_err(|e| e.to_string()).and_then(|d| merge::pick_face(&d).map(|x| x.0)),
        None => sfnt::Font::parse(TWEMOJI, 0),
    };
    let fb = get("--fallback").map(|p| std::fs::read(p).map_err(|e| e.to_string()).and_then(|d| sfnt::Font::parse(&d, 0)));
    let result = src.and_then(|s| {
        let fb = fb.transpose()?;
        merge::build(&s, fb.as_ref())
    });
    match result {
        Ok((f, rep)) => {
            let _ = std::fs::write(&out, f.serialize());
            eprintln!("{rep:?}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
