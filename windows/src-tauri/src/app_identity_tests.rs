//! Windows Task Manager titles the group of MoonBrowser processes with the file description in
//! moonbrowser.exe's version resource, and shows the executable's icon beside it. These tests
//! keep that identity in place.

const APP_NAME: &str = "MoonBrowser";

fn tauri_config() -> serde_json::Value {
    serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json parses")
}

/// The build writes `productName` into both FileDescription and ProductName, and embeds the
/// first `.ico` in `bundle.icon` as the executable's icon.
#[test]
fn build_config_names_the_executable_moonbrowser_and_gives_it_an_icon() {
    let cfg = tauri_config();
    assert_eq!(cfg["productName"].as_str(), Some(APP_NAME));
    let icons = cfg["bundle"]["icon"]
        .as_array()
        .expect("bundle.icon is a list");
    let ico = icons
        .iter()
        .filter_map(|v| v.as_str())
        .find(|p| p.ends_with(".ico"))
        .expect("bundle.icon lists an .ico file");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(ico);
    let bytes = std::fs::read(&path).expect("the .ico file exists");
    // ICONDIR header: reserved 0, type 1 (icon), at least one image.
    assert!(bytes.len() > 6, "{} is too short", path.display());
    assert_eq!(
        &bytes[0..4],
        &[0, 0, 1, 0],
        "{} is not an icon file",
        path.display()
    );
    assert!(u16::from_le_bytes([bytes[4], bytes[5]]) >= 1);
}

/// The build links the same version resource and icon into every binary of this crate, test
/// binaries included, so the running test binary carries what moonbrowser.exe carries.
#[cfg(target_os = "windows")]
mod windows_resources {
    use super::APP_NAME;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::Win32::System::LibraryLoader::FindResourceW;
    use windows::Win32::UI::WindowsAndMessaging::RT_GROUP_ICON;

    fn version_block() -> Vec<u8> {
        let exe = std::env::current_exe().unwrap();
        let path = HSTRING::from(exe.to_string_lossy().as_ref());
        unsafe {
            let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
            assert!(size > 0, "{} has no version resource", exe.display());
            let mut block = vec![0u8; size as usize];
            GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, block.as_mut_ptr().cast())
                .unwrap();
            block
        }
    }

    /// Looks up a value in the version block. Returns its address and the length the API
    /// reports: bytes for binary values, characters for string values.
    fn query(block: &[u8], sub_block: &str) -> Option<(*const u8, usize)> {
        let sub = HSTRING::from(sub_block);
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        let ok = unsafe {
            VerQueryValueW(
                block.as_ptr().cast(),
                PCWSTR(sub.as_ptr()),
                &mut ptr,
                &mut len,
            )
        };
        if !ok.as_bool() || ptr.is_null() {
            return None;
        }
        Some((ptr as *const u8, len as usize))
    }

    fn string_value(block: &[u8], name: &str) -> Option<String> {
        let (tptr, tlen) = query(block, "\\VarFileInfo\\Translation")?;
        let translation = unsafe { std::slice::from_raw_parts(tptr, tlen) };
        for pair in translation.chunks_exact(4) {
            let lang = u16::from_le_bytes([pair[0], pair[1]]);
            let codepage = u16::from_le_bytes([pair[2], pair[3]]);
            let key = format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\{name}");
            if let Some((ptr, chars)) = query(block, &key) {
                let wide = unsafe { std::slice::from_raw_parts(ptr as *const u16, chars) };
                let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
                return Some(String::from_utf16_lossy(&wide[..end]));
            }
        }
        None
    }

    #[test]
    fn version_resource_names_the_app_moonbrowser() {
        let block = version_block();
        assert_eq!(
            string_value(&block, "FileDescription").as_deref(),
            Some(APP_NAME)
        );
        assert_eq!(
            string_value(&block, "ProductName").as_deref(),
            Some(APP_NAME)
        );
    }

    #[test]
    fn executable_carries_the_app_icon() {
        let id = tauri::utils::platform::WINDOWS_APP_ICON_RESOURCE_ID;
        let found =
            unsafe { FindResourceW(None, PCWSTR(id as usize as *const u16), RT_GROUP_ICON) };
        assert!(
            !found.is_invalid(),
            "no icon resource {id} in the executable"
        );
    }
}
