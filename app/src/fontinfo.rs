//! What DirectWrite sees: which file the system uses for "Segoe UI Emoji" right now, and private collections that
//! hold a font from memory (the previews draw Twemoji or the imported font without installing anything).

use windows::Win32::Graphics::DirectWrite::*;
use windows_core::{Interface, HSTRING};

pub fn factory() -> windows_core::Result<IDWriteFactory7> {
    unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
}

/// The file behind "Segoe UI Emoji" in the system collection of this session (just the file name).
pub fn system_emoji_file() -> Option<String> {
    unsafe {
        let dw = factory().ok()?;
        let coll = dw.GetSystemFontCollection(false, DWRITE_FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE).ok()?;
        let mut idx = 0u32;
        let mut exists = windows_core::BOOL(0);
        coll.FindFamilyName(&HSTRING::from(crate::merge::FAMILY), &mut idx, &mut exists).ok()?;
        if !exists.as_bool() {
            return None;
        }
        let fam = coll.GetFontFamily(idx).ok()?;
        let font = fam.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?;
        let face = font.CreateFontFace().ok()?;
        let mut n = 0u32;
        face.GetFiles(&mut n, None).ok()?;
        if n == 0 {
            return None;
        }
        let mut files: Vec<Option<IDWriteFontFile>> = vec![None; n as usize];
        face.GetFiles(&mut n, Some(files.as_mut_ptr())).ok()?;
        let file = files.into_iter().next()??;
        let mut key = std::ptr::null_mut();
        let mut size = 0u32;
        file.GetReferenceKey(&mut key, &mut size).ok()?;
        let loader: IDWriteLocalFontFileLoader = file.GetLoader().ok()?.cast().ok()?;
        let len = loader.GetFilePathLengthFromKey(key, size).ok()?;
        let mut buf = vec![0u16; len as usize + 1];
        loader.GetFilePathFromKey(key, size, &mut buf).ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(crate::system::file_part(&path).to_string())
    }
}

/// A collection with one font from memory, and its family name as DirectWrite reads it.
pub struct MemFont {
    pub coll: IDWriteFontCollection2,
    pub family: String,
}

pub fn load_mem(dw: &IDWriteFactory7, data: &[u8]) -> windows_core::Result<MemFont> {
    unsafe {
        let loader = dw.CreateInMemoryFontFileLoader()?;
        dw.RegisterFontFileLoader(&loader)?;
        // no owner object: DirectWrite copies the data
        let file = loader.CreateInMemoryFontFileReference(dw, data.as_ptr() as *const _, data.len() as u32, None)?;
        let builder = dw.CreateFontSetBuilder()?;
        IDWriteFontSetBuilder1::AddFontFile(&builder, &file)?;
        let set = builder.CreateFontSet()?;
        let coll = dw.CreateFontCollectionFromFontSet(&set, DWRITE_FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE)?;
        let fam = coll.GetFontFamily(0)?;
        let names = fam.GetFamilyNames()?;
        let mut family = String::new();
        if let Ok(len) = names.GetStringLength(0) {
            let mut buf = vec![0u16; len as usize + 1];
            if names.GetString(0, &mut buf).is_ok() {
                family = String::from_utf16_lossy(&buf[..len as usize]);
            }
        }
        Ok(MemFont { coll, family })
    }
}
