//! %USERPROFILE%\.ilha-emoji\settings.json: the language and the imported font (if any). Nothing else is kept here;
//! what Apply changed lives in %ProgramData%\IlhaEmoji (system.rs).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Settings {
    /// "pt", "en" or absent (follows Windows)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// the font chosen with Import, shown in the preview and used by Apply
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported: Option<PathBuf>,
}

pub fn path() -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("ILHA_EMOJI_TEST_ROOT") {
        return Some(PathBuf::from(root).join("settings.json"));
    }
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".ilha-emoji").join("settings.json"))
}

pub fn load() -> Settings {
    path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(s: &Settings) {
    let Some(p) = path() else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, serde_json::to_vec_pretty(s).unwrap());
}
