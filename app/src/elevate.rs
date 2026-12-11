//! Apply and Revert run in a second copy of this exe started as administrator ("runas": Windows shows its prompt).
//! The window itself never runs elevated. The elevated copy writes its result to a JSON file the first one reads.

use crate::system::{self, Env, Outcome, Source};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows_core::HSTRING;

pub enum Action {
    Apply(Option<PathBuf>),
    Revert,
}

pub enum Done {
    Ok(Outcome),
    Cancelled,
    Failed(String),
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', ""))
}

/// Runs the action: in test mode (or already elevated) right here, otherwise in an elevated copy. Blocks until done.
pub fn run(action: Action) -> Done {
    let env = Env::get();
    if env.test || is_elevated() {
        return match perform(&env, &action) {
            Ok(o) => Done::Ok(o),
            Err(e) => Done::Failed(e),
        };
    }
    let result = std::env::temp_dir().join(format!("ilha-emoji-{}-{}.json", std::process::id(), system_time_ms()));
    let mut args = match &action {
        Action::Apply(None) => "--elevated apply".to_string(),
        Action::Apply(Some(p)) => format!("--elevated apply --source {}", quote(&p.to_string_lossy())),
        Action::Revert => "--elevated revert".to_string(),
    };
    args.push_str(&format!(" --result {}", quote(&result.to_string_lossy())));
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return Done::Failed(e.to_string()),
    };
    let (verb, file, params) = (HSTRING::from("runas"), HSTRING::from(exe.as_os_str()), HSTRING::from(args));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: windows_core::PCWSTR(verb.as_ptr()),
        lpFile: windows_core::PCWSTR(file.as_ptr()),
        lpParameters: windows_core::PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            return if e.code() == ERROR_CANCELLED.to_hresult() { Done::Cancelled } else { Done::Failed(e.message()) };
        }
        if info.hProcess.is_invalid() {
            return Done::Failed("no process".into());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = CloseHandle(info.hProcess);
    }
    let out = read_result(&result);
    let _ = std::fs::remove_file(&result);
    out
}

fn read_result(p: &Path) -> Done {
    match std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Outcome>(&b).ok()) {
        Some(o) if o.ok => Done::Ok(o),
        Some(o) => Done::Failed(o.message),
        None => Done::Failed("the elevated copy did not answer".into()),
    }
}

fn system_time_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

pub fn perform(env: &Env, action: &Action) -> Result<Outcome, String> {
    match action {
        Action::Apply(None) => system::apply(env, Source::Twemoji),
        Action::Apply(Some(p)) => system::apply(env, Source::File(p.clone())),
        Action::Revert => system::revert(env),
    }
}

/// The elevated side: `--elevated apply|revert [--source f] --result f`.
pub fn elevated_main(args: &[String]) -> i32 {
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let Some(result) = get("--result").map(PathBuf::from) else { return 2 };
    let action = match args.first().map(String::as_str) {
        Some("apply") => Action::Apply(get("--source").map(PathBuf::from)),
        Some("revert") => Action::Revert,
        _ => return 2,
    };
    let env = Env::get();
    let out = perform(&env, &action).unwrap_or_else(|e| Outcome { ok: false, message: e, file: None });
    let code = if out.ok { 0 } else { 1 };
    let _ = std::fs::write(&result, serde_json::to_vec(&out).unwrap());
    code
}

pub fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}
