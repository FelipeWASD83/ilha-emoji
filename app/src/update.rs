//! Updating from the GitHub releases (FelipeWASD83/ilha-emoji). The release carries IlhaEmoji-<version>-win-x64.zip;
//! its SHA-256 (GitHub's "digest" of the asset, or a .sha256 file next to it) is checked before anything else.
//!
//! Assisted, like the Acervo's: the app downloads the package, checks it, saves it in Downloads and shows it in
//! Explorer; the person unzips it and runs install.ps1. The app never unpacks or starts an exe by itself, because
//! antivirus behaviour detection flags an exe that an unsigned program unpacked (tested in the Acervo, 09/12/2026).
//!
//! Tests: ILHA_EMOJI_UPDATE_FEED points to a local release JSON (and local files), ILHA_EMOJI_DOWNLOAD_DIR to a test
//! folder.

use sha2::{Digest, Sha256};
use std::path::PathBuf;

const REPO: &str = "FelipeWASD83/ilha-emoji";

#[derive(Clone, Debug, Default)]
pub struct Available {
    pub latest: Option<String>,
    pub newer: bool,
    zip_url: Option<String>,
    sha256: Option<String>,
}

fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let mut it = s.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next()??, it.next().flatten().unwrap_or(0)))
}

fn fetch(url_or_path: &str) -> Result<Vec<u8>, String> {
    if url_or_path.starts_with("https://") {
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(60))).build().into();
        agent
            .get(url_or_path)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", concat!("ilha-emoji/", env!("CARGO_PKG_VERSION")))
            .call()
            .map_err(|e| e.to_string())?
            .body_mut()
            .with_config()
            .limit(200 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| e.to_string())
    } else if std::env::var_os("ILHA_EMOJI_UPDATE_FEED").is_some() {
        std::fs::read(url_or_path).map_err(|e| e.to_string())
    } else {
        Err("only https downloads".into())
    }
}

pub fn check() -> Result<Available, String> {
    let current = env!("CARGO_PKG_VERSION");
    let feed = std::env::var("ILHA_EMOJI_UPDATE_FEED").unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases/latest"));
    let bytes = match fetch(&feed) {
        Ok(b) => b,
        // no release yet (or a private repository) answers 404: nothing to update to
        Err(e) if e.contains("404") => return Ok(Available::default()),
        Err(e) => return Err(e),
    };
    let rel: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let tag = rel["tag_name"].as_str().unwrap_or("").to_string();
    let latest = parse_version(&tag).map(|_| tag.trim_start_matches(['v', 'V']).to_string());
    let newer = matches!((parse_version(&tag), parse_version(current)), (Some(a), Some(b)) if a > b);
    let assets = rel["assets"].as_array().cloned().unwrap_or_default();
    let zip = assets.iter().find(|a| a["name"].as_str().is_some_and(|n| n.starts_with("IlhaEmoji-") && n.ends_with("-win-x64.zip")));
    let zip_url = zip.and_then(|a| a["browser_download_url"].as_str()).map(str::to_string);
    let mut sha256 = zip.and_then(|a| a["digest"].as_str()).and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase);
    if sha256.is_none() {
        let name = zip.and_then(|a| a["name"].as_str()).unwrap_or("");
        let side = assets.iter().find(|a| a["name"].as_str() == Some(&format!("{name}.sha256")));
        if let Some(u) = side.and_then(|a| a["browser_download_url"].as_str()) {
            sha256 = fetch(u).ok().and_then(|b| String::from_utf8(b).ok()).and_then(|t| t.split_whitespace().next().map(str::to_lowercase));
        }
    }
    Ok(Available { latest, newer, zip_url, sha256 })
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The package has to carry the app and the installer at its top.
fn package_ok(zip_bytes: &[u8]) -> Result<(), String> {
    let z = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|e| e.to_string())?;
    let names: Vec<String> = z.file_names().flatten().filter(|n| !n.contains('/') && !n.contains('\\')).map(|n| n.into_owned()).collect();
    for need in ["IlhaEmoji.exe", "install.ps1"] {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(need)) {
            return Err(format!("the package has no {need}"));
        }
    }
    Ok(())
}

fn downloads_dir() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::*;
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Downloads and checks the newest release into Downloads and shows it in Explorer.
pub fn download() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dev = exe.components().any(|c| c.as_os_str().eq_ignore_ascii_case("target"));
    if dev && std::env::var_os("ILHA_EMOJI_UPDATE_FEED").is_none() {
        return Err("this is a build from the source folder; update it with git".into());
    }
    let a = check()?;
    if !a.newer {
        return Err("already up to date".into());
    }
    let latest = a.latest.ok_or("release without a version")?;
    let url = a.zip_url.ok_or("the release has no Windows package")?;
    let want = a.sha256.ok_or("the release has no SHA-256 to check the package")?;
    let bytes = fetch(&url)?;
    let got = sha256_hex(&bytes);
    if got != want {
        return Err(format!("package SHA-256 does not match ({got} instead of {want})"));
    }
    package_ok(&bytes)?;
    let dir = std::env::var_os("ILHA_EMOJI_DOWNLOAD_DIR").map(PathBuf::from).or_else(downloads_dir).ok_or("Downloads folder not found")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("IlhaEmoji-{latest}-win-x64.zip"));
    std::fs::write(&file, &bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    if std::env::var_os("ILHA_EMOJI_DOWNLOAD_DIR").is_none() {
        let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", file.display())).spawn();
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(parse_version("v1.2.10") > parse_version("1.2.9"));
        assert_eq!(parse_version("2.0"), Some((2, 0, 0)));
        assert_eq!(parse_version("beta"), None);
    }

    #[test]
    fn package_needs_app_and_installer() {
        use std::io::Write;
        let make = |names: &[&str]| {
            let mut buf = std::io::Cursor::new(Vec::new());
            {
                let mut z = zip::ZipWriter::new(&mut buf);
                let o: zip::write::SimpleFileOptions = Default::default();
                for n in names {
                    z.start_file(*n, o).unwrap();
                    z.write_all(b"x").unwrap();
                }
                z.finish().unwrap();
            }
            buf.into_inner()
        };
        assert!(package_ok(&make(&["IlhaEmoji.exe"])).unwrap_err().contains("install.ps1"));
        assert!(package_ok(&make(&["sub/IlhaEmoji.exe", "install.ps1"])).is_err());
        assert!(package_ok(&make(&["IlhaEmoji.exe", "install.ps1", "README.md"])).is_ok());
    }

    /// The whole download against a local release (the real package, when dist\ has one): saved, checked, and a
    /// wrong SHA-256 refused with nothing saved.
    #[test]
    fn download_from_local_feed() {
        let dir = std::env::temp_dir().join(format!("ilha-emoji-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../dist/IlhaEmoji-{}-win-x64.zip", env!("CARGO_PKG_VERSION")));
        let bytes = std::fs::read(&real).unwrap_or_else(|_| {
            use std::io::Write;
            let mut buf = std::io::Cursor::new(Vec::new());
            let mut z = zip::ZipWriter::new(&mut buf);
            for n in ["IlhaEmoji.exe", "install.ps1"] {
                z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b"x").unwrap();
            }
            z.finish().unwrap();
            buf.into_inner()
        });
        let zip_path = dir.join("IlhaEmoji-9.9.9-win-x64.zip");
        std::fs::write(&zip_path, &bytes).unwrap();
        let feed = |digest: &str| {
            let f = dir.join("feed.json");
            let j = serde_json::json!({"tag_name": "v9.9.9", "assets": [{"name": "IlhaEmoji-9.9.9-win-x64.zip",
                "browser_download_url": zip_path.to_str().unwrap(), "digest": format!("sha256:{digest}")}]});
            std::fs::write(&f, j.to_string()).unwrap();
            f
        };
        let out = dir.join("downloads");
        unsafe {
            std::env::set_var("ILHA_EMOJI_DOWNLOAD_DIR", &out);
            std::env::set_var("ILHA_EMOJI_UPDATE_FEED", feed(&"0".repeat(64)));
        }
        assert!(download().unwrap_err().contains("does not match"));
        assert!(!out.join("IlhaEmoji-9.9.9-win-x64.zip").exists());
        unsafe { std::env::set_var("ILHA_EMOJI_UPDATE_FEED", feed(&sha256_hex(&bytes))) };
        let saved = download().unwrap();
        assert_eq!(std::fs::read(&saved).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
