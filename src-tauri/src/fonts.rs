//! The families of typefaces the system has, by their names: what "a typeface of one's own" is
//! chosen among in the reader (READER.md, decision 11). Nothing is read of the fonts themselves,
//! and no file is copied: the page asks the system for the family by its name.
//!
//! Each system is asked its own way: DirectWrite on Windows (what the window draws with), Core
//! Text on a Mac, fontconfig's `fc-list` on Linux. A system that does not answer gives no family.

use crate::folder::find::fold;

/// The families the system has, in the alphabet's order (neither capitals nor accents count),
/// each once. Those a system keeps for itself (a name that starts with a dot, or with the `@` of
/// text set sideways) are left out.
pub fn families() -> Vec<String> {
    ordered(asked())
}

fn ordered(names: Vec<String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().map(|name| name.trim().to_string()).filter(|name| !name.is_empty() && !name.starts_with(['.', '@'])).collect();
    names.sort_by_cached_key(|name| (fold(name), name.clone()));
    names.dedup();
    names
}

#[cfg(windows)]
fn asked() -> Vec<String> {
    use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteLocalizedStrings};
    use windows::core::{BOOL, Result, w};

    /// The name in English when the font has one, else the first: a page finds the family by any.
    unsafe fn name_of(names: &IDWriteLocalizedStrings) -> Result<String> {
        let (mut at, mut there) = (0u32, BOOL(0));
        // SAFETY: both are written by the call, which outlives neither
        unsafe { names.FindLocaleName(w!("en-us"), &mut at, &mut there)? };
        let at = if there.as_bool() { at } else { 0 };
        // SAFETY: the buffer has room for the name and the zero that ends it
        let mut name = vec![0u16; unsafe { names.GetStringLength(at)? } as usize + 1];
        unsafe { names.GetString(at, &mut name)? };
        name.pop();
        Ok(String::from_utf16_lossy(&name))
    }

    let all = || -> Result<Vec<String>> {
        // SAFETY: DirectWrite's own objects, each used on this thread and let go at the end
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut collection: Option<IDWriteFontCollection> = None;
            factory.GetSystemFontCollection(&mut collection, false)?;
            let Some(collection) = collection else { return Ok(vec![]) };
            // (a font that cannot say its name does not take the others with it)
            Ok((0..collection.GetFontFamilyCount()).filter_map(|n| name_of(&collection.GetFontFamily(n).ok()?.GetFamilyNames().ok()?).ok()).collect())
        }
    };
    all().unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn asked() -> Vec<String> {
    use std::ffi::{CStr, c_char, c_void};

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerCopyAvailableFontFamilyNames() -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, at: isize) -> *const c_void;
        fn CFStringGetLength(string: *const c_void) -> isize;
        fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
        fn CFStringGetCString(string: *const c_void, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(object: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;

    // SAFETY: the array is ours until `CFRelease`, and its strings live as long as it does; each
    // is copied into a buffer of the size Core Foundation asks for, with the zero that ends it
    unsafe {
        let array = CTFontManagerCopyAvailableFontFamilyNames();
        if array.is_null() {
            return vec![];
        }
        let names = (0..CFArrayGetCount(array))
            .filter_map(|n| {
                let name = CFArrayGetValueAtIndex(array, n);
                let size = CFStringGetMaximumSizeForEncoding(CFStringGetLength(name), UTF8) + 1;
                let mut buffer = vec![0u8; usize::try_from(size).ok()?];
                (CFStringGetCString(name, buffer.as_mut_ptr().cast(), size, UTF8) != 0).then(|| CStr::from_bytes_until_nul(&buffer).ok().map(|name| name.to_string_lossy().into_owned())).flatten()
            })
            .collect();
        CFRelease(array);
        names
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn asked() -> Vec<String> {
    let said = std::process::Command::new("fc-list").args(["--format", "%{family[0]}\n"]).stdin(std::process::Stdio::null()).output();
    said.map(|said| String::from_utf8_lossy(&said.stdout).lines().map(str::to_string).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_each_there_once_in_the_alphabets_order() {
        let given = ["Verdana", "arial", "@SimSun", ".SF NS", "Écriture", "Arial Black", " Verdana ", "", "Zapfino"].map(String::from).to_vec();
        assert_eq!(ordered(given), ["arial", "Arial Black", "Écriture", "Verdana", "Zapfino"]);
    }

    /// What this computer has: every Windows and every Mac has Arial.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_system_says_its_families() {
        let families = families();
        assert!(families.iter().any(|name| name == "Arial"), "{families:?}");
        assert!(families.iter().all(|name| !name.contains('\0')));
    }
}
