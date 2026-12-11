//! What Apply and Revert change in Windows, and how the state is read back.
//!
//! Apply builds the font (Twemoji or an imported font, plus the glyphs it lacks taken from the person's own Segoe UI
//! Emoji), named "Segoe UI Emoji", writes it to the Fonts folder as IslandEmoji-<hash>.ttf and points the registry
//! value "Segoe UI Emoji (TrueType)" at it. seguiemj.ttf is never touched. The original value is saved first in
//! %ProgramData%\IlhaEmoji\backup.json and Revert writes back exactly that value (and type).
//!
//! ILHA_EMOJI_TEST_ROOT=<folder> moves everything into a test folder: the value lives in HKCU\Software\IlhaEmojiTest,
//! the Fonts folder is <folder>\Fonts and the data folder <folder>\data. Nothing in Windows changes then, no admin
//! rights are needed and no WM_FONTCHANGE goes out.

use crate::{merge, sfnt};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{HSTRING, PCWSTR};

pub const VALUE_NAME: &str = "Segoe UI Emoji (TrueType)";
pub const DEFAULT_FILE: &str = "seguiemj.ttf";
pub const FILE_PREFIX: &str = "IslandEmoji-";
const FONTS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
const TEST_KEY: &str = r"Software\IlhaEmojiTest\Fonts";

pub struct Env {
    pub test: bool,
    pub fonts_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl Env {
    pub fn get() -> Env {
        if let Some(root) = std::env::var_os("ILHA_EMOJI_TEST_ROOT").map(PathBuf::from) {
            return Env { test: true, fonts_dir: root.join("Fonts"), data_dir: root.join("data") };
        }
        let win = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let pd = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Env { test: false, fonts_dir: win.join("Fonts"), data_dir: pd.join("IlhaEmoji") }
    }

    fn key(&self) -> (HKEY, &'static str) {
        if self.test { (HKEY_CURRENT_USER, TEST_KEY) } else { (HKEY_LOCAL_MACHINE, FONTS_KEY) }
    }

    pub fn backup_path(&self) -> PathBuf {
        self.data_dir.join("backup.json")
    }

    pub fn state_path(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }

    /// Where a registry value points: a bare file name lives in the Fonts folder.
    pub fn resolve(&self, value: &str) -> PathBuf {
        let value = expand(value);
        let p = Path::new(&value);
        if p.is_absolute() { p.to_path_buf() } else { self.fonts_dir.join(value) }
    }
}

/// %VAR% expanded from the environment (a REG_EXPAND_SZ value like %SystemRoot%\Fonts\seguiemj.ttf).
fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) if j > 0 => {
                match std::env::var(&after[..j]) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => out.push_str(&rest[i..i + j + 2]),
                }
                rest = &after[j + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------ registry

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RegValue {
    /// None when the value did not exist
    pub data: Option<String>,
    /// REG_SZ (1) or REG_EXPAND_SZ (2)
    pub kind: u32,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn read_value(env: &Env) -> Result<RegValue, String> {
    let (root, sub) = env.key();
    let (sub, name) = (wide(sub), wide(VALUE_NAME));
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND | RRF_SUBKEY_WOW6464KEY;
    unsafe {
        let mut kind = REG_VALUE_TYPE(0);
        let mut size = 0u32;
        let r = RegGetValueW(root, PCWSTR(sub.as_ptr()), PCWSTR(name.as_ptr()), flags, Some(&mut kind), None, Some(&mut size));
        if r == ERROR_FILE_NOT_FOUND {
            return Ok(RegValue { data: None, kind: REG_SZ.0 });
        }
        if r != ERROR_SUCCESS {
            return Err(format!("RegGetValue: {}", r.0));
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
        let mut size2 = (buf.len() * 2) as u32;
        let r = RegGetValueW(root, PCWSTR(sub.as_ptr()), PCWSTR(name.as_ptr()), flags, Some(&mut kind), Some(buf.as_mut_ptr() as *mut _), Some(&mut size2));
        if r != ERROR_SUCCESS {
            return Err(format!("RegGetValue: {}", r.0));
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(RegValue { data: Some(String::from_utf16_lossy(&buf[..n])), kind: kind.0 })
    }
}

fn write_value(env: &Env, v: &RegValue) -> Result<(), String> {
    let (root, sub) = env.key();
    let (sub, name) = (wide(sub), wide(VALUE_NAME));
    unsafe {
        let mut key = HKEY::default();
        let access = KEY_SET_VALUE | KEY_QUERY_VALUE | KEY_WOW64_64KEY;
        let r = RegCreateKeyExW(root, PCWSTR(sub.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, access, None, &mut key, None);
        if r != ERROR_SUCCESS {
            return Err(if r == ERROR_ACCESS_DENIED { "access denied (needs admin)".into() } else { format!("RegCreateKeyEx: {}", r.0) });
        }
        let r = match &v.data {
            Some(d) => {
                let w = wide(d);
                let bytes = std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2);
                RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_VALUE_TYPE(v.kind), Some(bytes))
            }
            None => {
                let r = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
                if r == ERROR_FILE_NOT_FOUND { ERROR_SUCCESS } else { r }
            }
        };
        let _ = RegCloseKey(key);
        if r != ERROR_SUCCESS {
            return Err(format!("RegSetValueEx: {}", r.0));
        }
    }
    let back = read_value(env)?;
    if back.data != v.data {
        return Err("the registry value did not keep what was written".into());
    }
    Ok(())
}

/// The file part of a registry value ("IslandEmoji-ab12cd34.ttf" or a full path).
pub fn file_part(value: &str) -> &str {
    value.rsplit(['\\', '/']).next().unwrap_or(value)
}

pub fn is_ours(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        let f = file_part(v);
        f.len() > FILE_PREFIX.len() && f[..FILE_PREFIX.len()].eq_ignore_ascii_case(FILE_PREFIX)
    })
}

// ------------------------------------------------------------------ saved files

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Backup {
    pub value: RegValue,
    /// the value was already ours with no backup (an earlier install lost it): the Windows default is assumed
    #[serde(default)]
    pub assumed: bool,
    pub saved_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct State {
    pub applied: bool,
    #[serde(default)]
    pub file: Option<String>,
    /// "twemoji" or "imported"
    #[serde(default)]
    pub source: Option<String>,
    /// file name of the imported font
    #[serde(default)]
    pub source_name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub at: u64,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn load_backup(env: &Env) -> Option<Backup> {
    serde_json::from_slice(&std::fs::read(env.backup_path()).ok()?).ok()
}

pub fn load_state(env: &Env) -> State {
    std::fs::read(env.state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_state(env: &Env, s: &State) -> Result<(), String> {
    write_atomic(&env.state_path(), &serde_json::to_vec_pretty(s).unwrap())
}

// ------------------------------------------------------------------ state

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// the Windows font, nothing of ours
    Original,
    /// ours, and DirectWrite already resolves the family to our file
    Applied,
    /// ours in the registry, but the running system still uses the old file until the next sign-in
    AppliedPendingLogon,
    /// the original is back in the registry, but the running system still uses ours until the next sign-in
    RevertedPendingLogon,
    /// we applied it, but the value is no longer ours (a Windows update wrote it back)
    UndoneByWindows,
    /// the value is ours but the file is gone
    Broken,
}

#[derive(Clone, Debug, Serialize)]
pub struct Status {
    pub state: Kind,
    /// the registry value now
    pub value: Option<String>,
    /// the file DirectWrite uses for "Segoe UI Emoji" in this session
    pub active_file: Option<String>,
    /// "twemoji" or "imported", when applied
    pub source: Option<String>,
    pub source_name: Option<String>,
    pub has_backup: bool,
    pub test: bool,
}

pub fn status(env: &Env) -> Result<Status, String> {
    let v = read_value(env)?;
    let st = load_state(env);
    let ours = is_ours(v.data.as_deref());
    let active = if env.test { None } else { crate::fontinfo::system_emoji_file() };
    let active_ours = active.as_deref().is_some_and(|a| is_ours(Some(a)));
    let state = if ours {
        let exists = v.data.as_deref().is_some_and(|d| env.resolve(d).is_file());
        if !exists {
            Kind::Broken
        } else if env.test || active_ours {
            Kind::Applied
        } else {
            Kind::AppliedPendingLogon
        }
    } else if active_ours {
        Kind::RevertedPendingLogon
    } else if st.applied {
        Kind::UndoneByWindows
    } else {
        Kind::Original
    };
    Ok(Status {
        state,
        value: v.data,
        active_file: active,
        source: if ours { st.source.clone() } else { None },
        source_name: if ours { st.source_name.clone() } else { None },
        has_backup: env.backup_path().is_file(),
        test: env.test,
    })
}

// ------------------------------------------------------------------ apply and revert

pub enum Source {
    Twemoji,
    File(PathBuf),
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Outcome {
    pub ok: bool,
    pub message: String,
    #[serde(default)]
    pub file: Option<String>,
}

fn sha8(b: &[u8]) -> String {
    Sha256::digest(b).iter().take(4).map(|x| format!("{x:02x}")).collect()
}

/// Deletes our old font files; a file Windows still has open is deleted at the next restart instead.
fn remove_ours(env: &Env, keep: Option<&str>) -> Vec<String> {
    let mut later = Vec::new();
    let Ok(rd) = std::fs::read_dir(&env.fonts_dir) else { return later };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !is_ours(Some(&name)) || !name.to_ascii_lowercase().ends_with(".ttf") || keep.is_some_and(|k| k.eq_ignore_ascii_case(&name)) {
            continue;
        }
        if std::fs::remove_file(e.path()).is_err() && !env.test {
            let p = HSTRING::from(e.path().as_os_str());
            unsafe {
                let _ = MoveFileExW(&p, PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
            }
            later.push(name);
        }
    }
    later
}

fn font_changed(env: &Env) {
    if env.test {
        return;
    }
    unsafe {
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_FONTCHANGE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, None);
    }
}

/// Builds the font Apply would write, without touching Windows.
pub fn build_font(env: &Env, source: &Source, fallback_value: Option<&str>) -> Result<(Vec<u8>, merge::Report), String> {
    let src = match source {
        Source::Twemoji => sfnt::Font::parse(crate::TWEMOJI, 0)?,
        Source::File(p) => merge::pick_face(&std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?)?.0,
    };
    let fb_path = env.resolve(fallback_value.unwrap_or(DEFAULT_FILE));
    // the fallback is never our own font (that would copy our glyphs into themselves)
    let fb = if is_ours(Some(&fb_path.to_string_lossy())) { None } else { std::fs::read(&fb_path).ok() };
    let fb = match fb {
        Some(d) => Some(merge::pick_face(&d).map(|x| x.0).or_else(|_| sfnt::Font::parse(&d, 0))?),
        None => None,
    };
    let (f, rep) = merge::build(&src, fb.as_ref())?;
    Ok((f.serialize(), rep))
}

pub fn apply(env: &Env, source: Source) -> Result<Outcome, String> {
    let cur = read_value(env)?;
    // 1. the original value is saved once, before anything changes
    let backup = match load_backup(env) {
        Some(b) => b,
        None => {
            let b = if is_ours(cur.data.as_deref()) {
                Backup { value: RegValue { data: Some(DEFAULT_FILE.into()), kind: REG_SZ.0 }, assumed: true, saved_at: now() }
            } else {
                Backup { value: cur.clone(), assumed: false, saved_at: now() }
            };
            write_atomic(&env.backup_path(), &serde_json::to_vec_pretty(&b).unwrap())?;
            b
        }
    };
    // 2. an imported font is kept, so applying again after a Windows update still finds it
    let (source, source_kind, source_name) = match source {
        Source::Twemoji => (Source::Twemoji, "twemoji", None),
        Source::File(p) => {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "font.ttf".into());
            let keep = env.data_dir.join("imported").join(&name);
            if p != keep {
                let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                write_atomic(&keep, &bytes)?;
            }
            (Source::File(keep), "imported", Some(name))
        }
    };
    // 3. the font: the chosen one plus the glyphs it lacks, from the original Segoe UI Emoji
    let (bytes, _rep) = build_font(env, &source, backup.value.data.as_deref())?;
    let file = format!("{FILE_PREFIX}{}.ttf", sha8(&bytes));
    let path = env.fonts_dir.join(&file);
    if !path.is_file() || std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) != bytes.len() as u64 {
        write_atomic(&path, &bytes)?;
    }
    // 4. the registry points at it
    write_value(env, &RegValue { data: Some(file.clone()), kind: REG_SZ.0 })?;
    save_state(env, &State { applied: true, file: Some(file.clone()), source: Some(source_kind.into()), source_name, version: Some(env!("CARGO_PKG_VERSION").into()), at: now() })?;
    remove_ours(env, Some(&file));
    font_changed(env);
    Ok(Outcome { ok: true, message: "applied".into(), file: Some(file) })
}

pub fn revert(env: &Env) -> Result<Outcome, String> {
    let cur = read_value(env)?;
    let target = match load_backup(env) {
        Some(b) => b.value,
        None if is_ours(cur.data.as_deref()) => RegValue { data: Some(DEFAULT_FILE.into()), kind: REG_SZ.0 },
        None => {
            // nothing of ours in the registry: only leftovers to clean
            remove_ours(env, None);
            save_state(env, &State { applied: false, ..Default::default() })?;
            return Ok(Outcome { ok: true, message: "already original".into(), file: None });
        }
    };
    write_value(env, &target)?;
    let later = remove_ours(env, None);
    save_state(env, &State { applied: false, at: now(), ..Default::default() })?;
    let _ = std::fs::remove_file(env.backup_path());
    let _ = std::fs::remove_dir_all(env.data_dir.join("imported"));
    font_changed(env);
    let message = if later.is_empty() { "reverted".to_string() } else { format!("reverted; {} file(s) removed at the next restart", later.len()) };
    Ok(Outcome { ok: true, message, file: target.data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ours_by_file_name() {
        assert!(is_ours(Some("IslandEmoji-ab12cd34.ttf")));
        assert!(is_ours(Some(r"C:\Windows\Fonts\islandemoji-ab12cd34.ttf")));
        assert!(!is_ours(Some("seguiemj.ttf")));
        assert!(!is_ours(Some("IslandEmoji-")));
        assert!(!is_ours(None));
    }

    #[test]
    fn expands_variables() {
        let root = std::env::var("SystemRoot").unwrap();
        assert_eq!(expand(r"%SystemRoot%\Fonts\a.ttf"), format!(r"{root}\Fonts\a.ttf"));
        assert_eq!(expand("100% %NOPE_X% a"), "100% %NOPE_X% a");
    }
}
