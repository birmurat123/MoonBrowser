//! Detects when the browser window is completely covered by other windows (or sits on another
//! virtual desktop). The embedded engine does not do this itself and keeps drawing pages nobody
//! can see at the full refresh rate.

/// (left, top, right, bottom) in physical screen pixels.
pub type Area = (i32, i32, i32, i32);

/// True when the union of `covers` hides every pixel of `target`.
pub fn fully_covered(target: Area, covers: impl IntoIterator<Item = Area>) -> bool {
    if target.0 >= target.2 || target.1 >= target.3 {
        return false;
    }
    let mut left = vec![target];
    for c in covers {
        let mut next = Vec::with_capacity(left.len() + 3);
        for r in left {
            let i = (r.0.max(c.0), r.1.max(c.1), r.2.min(c.2), r.3.min(c.3));
            if i.0 >= i.2 || i.1 >= i.3 {
                next.push(r);
                continue;
            }
            for part in [
                (r.0, r.1, r.2, i.1),
                (r.0, i.3, r.2, r.3),
                (r.0, i.1, i.0, i.3),
                (i.2, i.1, r.2, i.3),
            ] {
                if part.0 < part.2 && part.1 < part.3 {
                    next.push(part);
                }
            }
        }
        left = next;
        if left.is_empty() {
            return true;
        }
    }
    false
}

#[cfg(target_os = "windows")]
pub fn is_window_covered(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::{COLORREF, HWND, RECT};
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, RGN_ERROR};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetLayeredWindowAttributes, GetWindow, GetWindowLongW, IsIconic, IsWindowVisible,
        GWL_EXSTYLE, GW_HWNDPREV, LWA_ALPHA, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    unsafe fn cloaked(h: HWND) -> bool {
        let mut v = 0u32;
        unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut v as *mut u32).cast(), 4) }.is_ok()
            && v != 0
    }
    unsafe fn bounds(h: HWND) -> Option<Area> {
        let mut r = RECT::default();
        unsafe {
            DwmGetWindowAttribute(
                h,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut r as *mut RECT).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
        }
        .ok()?;
        Some((r.left, r.top, r.right, r.bottom))
    }
    /// Only windows that are certainly opaque count, so a see-through overlay never does.
    unsafe fn opaque(h: HWND) -> bool {
        unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if ex & (WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0 | WS_EX_TOOLWINDOW.0) != 0 {
                return false;
            }
            if ex & WS_EX_LAYERED.0 != 0 {
                let (mut key, mut alpha, mut flags) = (COLORREF(0), 0u8, Default::default());
                let known =
                    GetLayeredWindowAttributes(h, Some(&mut key), Some(&mut alpha), Some(&mut flags))
                        .is_ok();
                if !known || flags != LWA_ALPHA || alpha != 255 {
                    return false;
                }
            }
            let mut rgn = RECT::default();
            GetWindowRgnBox(h, &mut rgn) == RGN_ERROR
        }
    }

    unsafe {
        // Hidden and minimized windows are handled by the minimize path.
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        if cloaked(hwnd) {
            return true;
        }
        let Some(target) = bounds(hwnd) else { return false };
        let mut covers = Vec::new();
        let mut cur = hwnd;
        // Bounded: the window order can change while it is being walked.
        for _ in 0..2048 {
            let Ok(above) = GetWindow(cur, GW_HWNDPREV) else { break };
            cur = above;
            if IsWindowVisible(cur).as_bool()
                && !IsIconic(cur).as_bool()
                && !cloaked(cur)
                && opaque(cur)
            {
                covers.extend(bounds(cur));
            }
        }
        fully_covered(target, covers)
    }
}

/// True when someone may be watching this window through a stream, call or recording. Windows does
/// not tell a window that it is being captured, so this looks for a capture hook loaded into this
/// process, or for any app that is recording from a microphone right now. Nothing is recorded here.
#[cfg(target_os = "windows")]
pub fn may_be_shared() -> bool {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    unsafe {
        if GetModuleHandleW(windows::core::w!("DiscordHook64.dll")).is_ok() {
            return true;
        }
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let active = microphone_active().unwrap_or(false);
        if com {
            CoUninitialize();
        }
        active
    }
}

#[cfg(target_os = "windows")]
unsafe fn microphone_active() -> windows::core::Result<bool> {
    use windows::Win32::Media::Audio::{
        eCapture, AudioSessionStateActive, IAudioSessionManager2, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let mics = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for i in 0..mics.GetCount()? {
            // One broken device must not hide the others.
            let Ok(manager) = mics.Item(i).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else {
                continue;
            };
            let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
            for j in 0..sessions.GetCount().unwrap_or(0) {
                if sessions.GetSession(j).and_then(|s| s.GetState()) == Ok(AudioSessionStateActive) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::fully_covered;

    const T: (i32, i32, i32, i32) = (100, 100, 900, 700);

    #[test]
    fn one_window_over_everything_covers() {
        assert!(fully_covered(T, [(0, 0, 1920, 1080)]));
        assert!(fully_covered(T, [T]));
    }

    #[test]
    fn any_visible_pixel_means_not_covered() {
        assert!(!fully_covered(T, []));
        assert!(!fully_covered(T, [(101, 100, 900, 700)]));
        assert!(!fully_covered(T, [(100, 100, 900, 699)]));
        assert!(!fully_covered(T, [(0, 0, 500, 1080), (501, 0, 1920, 1080)]));
        assert!(!fully_covered(T, [(200, 200, 300, 300)]));
    }

    #[test]
    fn several_windows_cover_together() {
        assert!(fully_covered(T, [(0, 0, 500, 1080), (500, 0, 1920, 1080)]));
        assert!(fully_covered(
            T,
            [(200, 200, 800, 600), (0, 0, 1000, 250), (0, 550, 1000, 800), (0, 0, 250, 800), (750, 0, 1000, 800)]
        ));
    }

    #[test]
    fn an_empty_window_is_never_covered() {
        assert!(!fully_covered((5, 5, 5, 5), [(0, 0, 10, 10)]));
    }
}
