#[cfg(target_os = "windows")]
mod imp {
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::{
    ApplicationAssociationRegistration, IApplicationAssociationRegistration, SHChangeNotify,
    ShellExecuteW, AL_EFFECTIVE, AT_URLPROTOCOL, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_core::{w, HSTRING, PCWSTR};

const PROG_ID: &str = "MoonBrowserHTML";

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn write_hkcu_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        let hsub = HSTRING::from(subkey);
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &hsub,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if status.0 != 0 {
            return Err(format!("RegCreateKeyExW({}) failed: {}", subkey, status.0));
        }
        let wide = to_wide_null(data);
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        let name_h = value_name.map(HSTRING::from);
        let name_ptr = match &name_h {
            Some(h) => PCWSTR::from_raw(h.as_ptr()),
            None => PCWSTR::null(),
        };
        let set_status = RegSetValueExW(hkey, name_ptr, None, REG_SZ, Some(bytes));
        let _ = RegCloseKey(hkey);
        if set_status.0 != 0 {
            return Err(format!("RegSetValueExW failed: {}", set_status.0));
        }
        Ok(())
    }
}

fn read_hkcu_sz(subkey: &str, value_name: &str) -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        let hsub = HSTRING::from(subkey);
        if RegOpenKeyExW(HKEY_CURRENT_USER, &hsub, None, KEY_READ, &mut hkey).0 != 0 {
            return None;
        }
        let hname = HSTRING::from(value_name);
        let mut typ = REG_VALUE_TYPE(0);
        let mut buf_len = 0u32;
        if RegQueryValueExW(hkey, &hname, None, Some(&mut typ), None, Some(&mut buf_len)).0 != 0
            || buf_len == 0
        {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; buf_len as usize];
        let res = RegQueryValueExW(
            hkey,
            &hname,
            None,
            Some(&mut typ),
            Some(buf.as_mut_ptr()),
            Some(&mut buf_len),
        );
        let _ = RegCloseKey(hkey);
        if res.0 != 0 {
            return None;
        }
        let u16s: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&w| w != 0)
            .collect();
        Some(String::from_utf16_lossy(&u16s))
    }
}

/// Register MoonBrowser per-user in HKCU (no admin rights needed) so Windows 11 Default Apps
/// lists MoonBrowser for http, https, .htm, and .html.
pub fn register_per_user_browser_capabilities() -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Cannot resolve exe path: {}", e))?
        .to_string_lossy()
        .to_string();
    let open_cmd = format!("\"{}\" \"%1\"", exe);
    let icon_str = format!("{},0", exe);

    // ProgID handler
    write_hkcu_sz(
        &format!("Software\\Classes\\{}", PROG_ID),
        None,
        "MoonBrowser HTML Document",
    )?;
    write_hkcu_sz(
        &format!("Software\\Classes\\{}\\DefaultIcon", PROG_ID),
        None,
        &icon_str,
    )?;
    write_hkcu_sz(
        &format!("Software\\Classes\\{}\\shell\\open\\command", PROG_ID),
        None,
        &open_cmd,
    )?;

    // StartMenuInternet client entry + Capabilities
    let client_base = "Software\\Clients\\StartMenuInternet\\MoonBrowser";
    write_hkcu_sz(client_base, None, "MoonBrowser")?;
    write_hkcu_sz(&format!("{}\\DefaultIcon", client_base), None, &icon_str)?;
    write_hkcu_sz(
        &format!("{}\\shell\\open\\command", client_base),
        None,
        &open_cmd,
    )?;

    let caps = format!("{}\\Capabilities", client_base);
    write_hkcu_sz(&caps, Some("ApplicationName"), "MoonBrowser")?;
    write_hkcu_sz(
        &caps,
        Some("ApplicationDescription"),
        "Lightweight, private, dark web browser",
    )?;
    write_hkcu_sz(&caps, Some("ApplicationIcon"), &icon_str)?;
    write_hkcu_sz(&format!("{}\\URLAssociations", caps), Some("http"), PROG_ID)?;
    write_hkcu_sz(&format!("{}\\URLAssociations", caps), Some("https"), PROG_ID)?;
    write_hkcu_sz(&format!("{}\\FileAssociations", caps), Some(".htm"), PROG_ID)?;
    write_hkcu_sz(&format!("{}\\FileAssociations", caps), Some(".html"), PROG_ID)?;

    write_hkcu_sz("Software\\RegisteredApplications", Some("MoonBrowser"), &caps)?;

    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

fn query_current_default_progid_com(protocol: &str) -> Option<String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();
        if hr.is_err() && hr != RPC_E_CHANGED_MODE {
            return None;
        }
        let result = (|| -> Option<String> {
            let aar: IApplicationAssociationRegistration =
                CoCreateInstance(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER)
                    .ok()?;
            let hproto = HSTRING::from(protocol);
            let pwstr = aar
                .QueryCurrentDefault(&hproto, AT_URLPROTOCOL, AL_EFFECTIVE)
                .ok()?;
            let s = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void));
            s
        })();
        if should_uninit {
            CoUninitialize();
        }
        result.filter(|s| !s.trim().is_empty())
    }
}

/// Resolve the user's effective default ProgId for a URL protocol (e.g. `"https"`):
/// 1) Official COM `IApplicationAssociationRegistration::QueryCurrentDefault` (preferred)
/// 2) Windows 11 24H2+ `UrlAssociations\<proto>\UserChoiceLatest\ProgId`
/// 3) Legacy `UrlAssociations\<proto>\UserChoice`
pub fn current_default_progid(protocol: &str) -> Option<String> {
    if let Some(p) = query_current_default_progid_com(protocol) {
        return Some(p);
    }
    let latest_key = format!(
        "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\{}\\UserChoiceLatest\\ProgId",
        protocol
    );
    if let Some(p) = read_hkcu_sz(&latest_key, "ProgId").filter(|s| !s.trim().is_empty()) {
        return Some(p);
    }
    let legacy_key = format!(
        "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\{}\\UserChoice",
        protocol
    );
    read_hkcu_sz(&legacy_key, "ProgId").filter(|s| !s.trim().is_empty())
}

/// Returns true if MoonBrowser (`MoonBrowserHTML`) is currently the user's effective default
/// HTTPS handler on Windows.
pub fn is_default_browser() -> bool {
    current_default_progid("https")
        .map(|v| v.trim().eq_ignore_ascii_case(PROG_ID))
        .unwrap_or(false)
}

/// Ensure per-user browser registration exists and open Windows 11 Default Apps directly to MoonBrowser.
pub fn open_default_browser_settings() -> Result<(), String> {
    let _ = register_per_user_browser_capabilities();
    let uri = HSTRING::from("ms-settings:defaultapps?registeredAppUser=MoonBrowser");
    unsafe {
        let res = ShellExecuteW(
            None,
            w!("open"),
            &uri,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if (res.0 as isize) <= 32 {
            // Fallback to general Default Apps settings page
            let fallback = HSTRING::from("ms-settings:defaultapps");
            let res2 = ShellExecuteW(
                None,
                w!("open"),
                &fallback,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if (res2.0 as isize) <= 32 {
                return Err("Could not open Windows Default Apps settings.".to_string());
            }
        }
    }
    Ok(())
}
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::path::PathBuf;
    use std::process::Command;

    const DESKTOP_ID: &str = "moonbrowser.desktop";

    fn desktop_file_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join("applications").join(DESKTOP_ID))
    }

    /// Ensure a user-level `.desktop` file exists so xdg-settings and desktop environments can
    /// set MoonBrowser as default for http/https/html (including when launched from an AppImage).
    pub fn register_per_user_browser_capabilities() -> Result<(), String> {
        let Some(path) = desktop_file_path() else {
            return Ok(());
        };
        let exe = std::env::var("APPIMAGE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .map(|p| p.to_string_lossy().to_string())
            })
            .unwrap_or_else(|| "moonbrowser".to_string());
        let exec_line = if exe.contains(' ') {
            format!("\"{}\" %U", exe)
        } else {
            format!("{} %U", exe)
        };
        let content = format!(
            "[Desktop Entry]\nName=MoonBrowser\nComment=Fast, dark, lightweight privacy browser\nExec={}\nIcon=moonbrowser\nTerminal=false\nType=Application\nCategories=Network;WebBrowser;\nMimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;application/xhtml+xml;\nStartupNotify=true\nStartupWMClass=moonbrowser\n",
            exec_line
        );
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let needs_write = std::fs::read_to_string(&path)
            .map(|existing| existing != content)
            .unwrap_or(true);
        if needs_write {
            std::fs::write(&path, content)
                .map_err(|e| format!("Failed to write desktop entry: {}", e))?;
            if let Some(parent) = path.parent() {
                let _ = Command::new("update-desktop-database").arg(parent).status();
            }
        }
        Ok(())
    }

    pub fn current_default_progid(_protocol: &str) -> Option<String> {
        let out = Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    pub fn is_default_browser() -> bool {
        current_default_progid("https")
            .map(|v| v.to_ascii_lowercase().contains("moonbrowser"))
            .unwrap_or(false)
    }

    pub fn open_default_browser_settings() -> Result<(), String> {
        let _ = register_per_user_browser_capabilities();
        let st = Command::new("xdg-settings")
            .args(["set", "default-web-browser", DESKTOP_ID])
            .status();
        let _ = Command::new("xdg-mime")
            .args([
                "default",
                DESKTOP_ID,
                "x-scheme-handler/http",
                "x-scheme-handler/https",
                "text/html",
                "application/xhtml+xml",
            ])
            .status();
        match st {
            Ok(s) if s.success() => Ok(()),
            _ => Err(
                "Could not set default browser automatically. Run: xdg-settings set default-web-browser moonbrowser.desktop"
                    .to_string(),
            ),
        }
    }
}

pub use imp::{
    current_default_progid, is_default_browser, open_default_browser_settings,
    register_per_user_browser_capabilities,
};

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn resolves_effective_https_default_progid() {
        let resolved = current_default_progid("https");
        println!(
            "resolved={:?}, is_default={}",
            resolved,
            is_default_browser()
        );
        assert!(resolved.is_some(), "expected an effective https ProgId");
    }
}
