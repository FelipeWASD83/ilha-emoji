use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../icone/icone.ico");
    // version block from Cargo.toml: install.ps1 and the Desktop Glow read ProductVersion from the exe
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
    let nums: Vec<u16> = ver.split('.').map(|n| n.parse().unwrap_or(0)).chain(std::iter::repeat(0)).take(4).collect();
    let comma = nums.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let esc = |p: PathBuf| p.to_string_lossy().replace('\\', "\\\\");
    let icon = dir.join("../icone/icone.ico");
    let icon_line = if icon.exists() { format!("1 ICON \"{}\"\n", esc(icon)) } else { String::new() };
    let rc = format!(
        r#"{icon_line}1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "github.com/FelipeWASD83"
      VALUE "FileDescription", "Island Emoji"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "IlhaEmoji"
      VALUE "OriginalFilename", "IlhaEmoji.exe"
      VALUE "ProductName", "Island Emoji"
      VALUE "ProductVersion", "{ver}"
      VALUE "LegalCopyright", "MIT. Emoji art: Twemoji, by Twitter and contributors, CC-BY 4.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        manifest = esc(dir.join("app.manifest")),
    );
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_optional().unwrap();
}
