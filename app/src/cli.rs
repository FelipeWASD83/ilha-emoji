//! The command line (for the Desktop Glow and for scripts), without a window:
//!   IlhaEmoji.exe status [--json]
//!   IlhaEmoji.exe apply [--source <font.ttf|font.ttc>]
//!   IlhaEmoji.exe revert
//! apply and revert ask for admin permission (the Windows prompt) unless already elevated.
//! Exit codes: 0 done, 1 failed, 2 wrong use, 3 cancelled in the Windows prompt.
//! The exe is a window program: to wait for it from PowerShell, use Start-Process -Wait or pipe it (| Out-String).

use crate::elevate::{self, Action, Done};
use crate::system::{self, Env, Kind};
use std::io::Write;
use std::path::PathBuf;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Console::*;
use windows_core::w;

/// Output goes to the console that started us (or to the pipe it gave us).
fn attach() {
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE).unwrap_or_default();
        if !out.is_invalid() && !out.0.is_null() {
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
            if let Ok(h) = CreateFileW(w!("CONOUT$"), (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0, FILE_SHARE_WRITE | FILE_SHARE_READ, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) {
                let _ = SetStdHandle(STD_OUTPUT_HANDLE, h);
                let _ = SetStdHandle(STD_ERROR_HANDLE, h);
            }
        }
    }
}

fn say(s: &str) {
    let mut o = std::io::stdout();
    let _ = writeln!(o, "{s}");
    let _ = o.flush();
}

pub fn main(cmd: &str, args: &[String]) -> i32 {
    attach();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    match cmd {
        "status" => {
            let env = Env::get();
            match system::status(&env) {
                Ok(s) => {
                    if args.iter().any(|a| a == "--json") {
                        say(&serde_json::to_string_pretty(&s).unwrap());
                    } else {
                        let what = match s.state {
                            Kind::Original => "original",
                            Kind::Applied => "applied",
                            Kind::AppliedPendingLogon => "applied (sign out and back in to see it)",
                            Kind::RevertedPendingLogon => "original (sign out and back in to see it)",
                            Kind::UndoneByWindows => "undone by Windows (apply again)",
                            Kind::Broken => "broken: the registry points at a missing file",
                        };
                        say(what);
                        say(&format!("registry: {}", s.value.as_deref().unwrap_or("(none)")));
                        if let Some(a) = &s.active_file {
                            say(&format!("in use now: {a}"));
                        }
                    }
                    0
                }
                Err(e) => {
                    say(&format!("error: {e}"));
                    1
                }
            }
        }
        "apply" | "revert" => {
            let action = if cmd == "apply" { Action::Apply(get("--source").map(PathBuf::from)) } else { Action::Revert };
            if let Action::Apply(Some(p)) = &action {
                if !p.is_file() {
                    say(&format!("error: {} not found", p.display()));
                    return 2;
                }
            }
            match elevate::run(action) {
                Done::Ok(o) => {
                    say(&o.message);
                    if let Some(f) = o.file {
                        say(&format!("registry: {f}"));
                    }
                    say("sign out and back in to see it everywhere");
                    0
                }
                Done::Cancelled => {
                    say("cancelled in the Windows prompt");
                    3
                }
                Done::Failed(e) => {
                    say(&format!("error: {e}"));
                    1
                }
            }
        }
        _ => 2,
    }
}
