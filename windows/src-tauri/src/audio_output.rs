//! Cross-platform audio output device enumeration & per-tab/global routing.
//!
//! * Windows: enumerates active audio playback endpoints directly via Win32 `winmm.dll`
//!   (`waveOutGetNumDevs` / `waveOutGetDevCapsW`, <1 ms, zero COM overhead). `audio_route.js` runs
//!   in every page, moves its sound to the chosen device and keeps device names away from the site.
//! * Linux: enumerates PulseAudio / PipeWire sinks via `pactl list short sinks`.
//! * `""` means System default.

use once_cell::sync::Lazy;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AudioOutput {
    pub id: String,
    pub name: String,
}

static TAB_AUDIO_OVERRIDES: Lazy<Mutex<HashMap<String, String>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// Sanitize a device label/id (trim, strip control characters, cap length).
pub fn sanitize_device_name(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect()
}

pub fn set_tab_override(tab_id: &str, device: &str) {
    let clean = sanitize_device_name(device);
    let mut map = TAB_AUDIO_OVERRIDES.lock().unwrap();
    if clean.is_empty() {
        map.remove(tab_id);
    } else {
        map.insert(tab_id.to_string(), clean);
    }
}

pub fn get_tab_override(tab_id: &str) -> String {
    TAB_AUDIO_OVERRIDES
        .lock()
        .unwrap()
        .get(tab_id)
        .cloned()
        .unwrap_or_default()
}

pub fn clear_tab_override(tab_id: &str) {
    TAB_AUDIO_OVERRIDES.lock().unwrap().remove(tab_id);
}

/// Effective audio output device for `tab_id`: per-tab override if set, else global setting.
/// Empty string means System Default.
pub fn effective_device_for_tab(tab_id: &str, global_device: &str) -> String {
    let ov = get_tab_override(tab_id);
    if !ov.is_empty() {
        ov
    } else {
        sanitize_device_name(global_device)
    }
}

/// Only Linux still routes with this snippet; Windows uses `audio_route.js`.
#[cfg(any(not(target_os = "windows"), test))]
/// Build a safe JS snippet that routes `<audio>` and `<video>` elements in a tab to the
/// requested playback device via `HTMLMediaElement.prototype.setSinkId`.
/// Passing `""` resets media elements back to the system default device.
pub fn build_set_sink_script(device_label: &str) -> String {
    let clean = sanitize_device_name(device_label);
    let label_json = serde_json::to_string(&clean).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(async function() {{
  try {{
    var target = {label_json};
    Object.defineProperty(window, '__moonAudioSinkLabel', {{ value: target, writable: true, enumerable: false, configurable: true }});
    if (!HTMLMediaElement || !HTMLMediaElement.prototype || typeof HTMLMediaElement.prototype.setSinkId !== 'function') return;
    var sinkId = '';
    if (target) {{
      if (!navigator.mediaDevices || typeof navigator.mediaDevices.enumerateDevices !== 'function') return;
      var devs = await navigator.mediaDevices.enumerateDevices();
      var outs = devs.filter(function(d) {{ return d && d.kind === 'audiooutput' && d.deviceId; }});
      var tl = target.toLowerCase();
      var match = outs.find(function(d) {{ return (d.label || '').toLowerCase() === tl; }})
        || outs.find(function(d) {{ return (d.label || '').toLowerCase().indexOf(tl) !== -1 || tl.indexOf((d.label || '').toLowerCase()) !== -1 && (d.label || '').length >= 4; }});
      if (!match) return;
      sinkId = match.deviceId;
    }}
    var apply = function(el) {{
      try {{ if (el && typeof el.setSinkId === 'function') el.setSinkId(sinkId).catch(function() {{}}); }} catch (_) {{}}
    }};
    document.querySelectorAll('audio, video').forEach(apply);
    if (!HTMLMediaElement.prototype.__moonSinkHooked) {{
      Object.defineProperty(HTMLMediaElement.prototype, '__moonSinkHooked', {{ value: true, enumerable: false }});
      var origPlay = HTMLMediaElement.prototype.play;
      HTMLMediaElement.prototype.play = function() {{
        try {{
          var wanted = window.__moonAudioSinkLabel;
          if (typeof wanted === 'string' && wanted && this.sinkId !== sinkId && sinkId) {{
            this.setSinkId(sinkId).catch(function() {{}});
          }}
        }} catch (_) {{}}
        return origPlay.apply(this, arguments);
      }};
    }}
  }} catch (_) {{}}
}})();"#,
        label_json = label_json
    )
}

/// Page script that moves a page's sound to the chosen device (see the comments in the file).
/// `token` keeps page scripts from talking to it, `device` is empty for the default device.
#[cfg(target_os = "windows")]
pub fn build_route_script(token: &str, device: &str) -> String {
    let device = serde_json::to_string(&sanitize_device_name(device)).unwrap_or_else(|_| "\"\"".to_string());
    // The token goes in first: a device name is free text and must not be searched for placeholders.
    include_str!("audio_route.js")
        .replacen("__MOON_TOKEN__", token, 1)
        .replacen("\"__MOON_DEVICE__\"", &device, 1)
}

/// Live command for `audio_route.js` in a page that is already open. Evaluates to its state.
#[cfg(target_os = "windows")]
pub fn build_route_call(token: &str, device: Option<&str>) -> String {
    let token = serde_json::to_string(token).unwrap_or_default();
    match device {
        Some(d) => {
            let d = serde_json::to_string(&sanitize_device_name(d)).unwrap_or_else(|_| "\"\"".to_string());
            format!("window.__moonAudioRoute && window.__moonAudioRoute({token}, 'set', {d})")
        }
        None => format!("window.__moonAudioRoute && window.__moonAudioRoute({token}, 'status')"),
    }
}

/// Let pages play on a device other than the default one, in every normal profile of an engine
/// folder. Private tabs and Ghost Windows stay on the default device: the engine never hands this
/// permission to a private profile, and it is one difference less between Ghost users.
///
/// Must run before that engine starts: it reads these files once and later overwrites them.
#[cfg(target_os = "windows")]
pub fn allow_device_choice(user_data_folder: &std::path::Path) {
    let root = user_data_folder.join("EBWebView");
    let mut profiles = vec!["WV2Profile_browsing".to_string()];
    // Containers that had to move into the main engine
    for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("WV2Profile_container-") {
            profiles.push(name);
        }
    }
    for profile in profiles {
        if let Err(e) = allow_in_profile(&root.join(&profile)) {
            eprintln!("audio output selection is not available in {profile}: {e}");
        }
    }
}

///
/// The engine ties that to its "speaker selection" site permission, which has no prompt and no API,
/// so the profile's default is set in its settings file. This does not include the microphone. The
/// permission would also show device names to sites, which `audio_route.js` prevents on every page.
#[cfg(target_os = "windows")]
fn allow_in_profile(dir: &std::path::Path) -> std::io::Result<()> {
    const KEY: &str = "speaker_selection";
    const ALLOW: u64 = 1;
    let bad = |e: serde_json::Error| std::io::Error::new(std::io::ErrorKind::InvalidData, e);

    let file = dir.join("Preferences");
    let mut prefs = match std::fs::read(&file) {
        Ok(raw) => serde_json::from_slice::<serde_json::Value>(&raw).map_err(bad)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let mut node = &mut prefs;
    for key in ["profile", "default_content_setting_values"] {
        let Some(map) = node.as_object_mut() else {
            return Err(std::io::ErrorKind::InvalidData.into());
        };
        node = map.entry(key).or_insert_with(|| serde_json::json!({}));
    }
    let Some(values) = node.as_object_mut() else {
        return Err(std::io::ErrorKind::InvalidData.into());
    };
    if values.get(KEY).and_then(|v| v.as_u64()) == Some(ALLOW) {
        return Ok(());
    }
    values.insert(KEY.to_string(), ALLOW.into());

    // Never leave a half-written settings file behind.
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("Preferences.moon.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&prefs).map_err(bad)?)?;
    std::fs::rename(&tmp, &file).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// One answer for a whole tab from the states its frames report.
#[cfg(target_os = "windows")]
pub fn combine_route_states(page: Option<&str>, frames: &[String]) -> &'static str {
    match page {
        None => "idle",
        Some("pending") => "pending",
        Some("missing") => "missing",
        Some("unsupported") => "insecure",
        Some("blocked" | "blocked-quiet") => "blocked",
        Some("ok") if frames.iter().any(|f| f == "blocked") => "embedded",
        Some("ok") if frames.iter().any(|f| f == "pending") => "pending",
        Some("off") => "off",
        Some(_) => "ok",
    }
}

#[cfg(target_os = "windows")]
pub fn list_audio_outputs() -> Vec<AudioOutput> {
    #[repr(C)]
    struct WaveOutCapsW {
        w_mid: u16,
        w_pid: u16,
        v_driver_version: u32,
        sz_pname: [u16; 32],
        dw_formats: u32,
        w_channels: u16,
        w_reserved1: u16,
        dw_support: u32,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutGetNumDevs() -> u32;
        fn waveOutGetDevCapsW(u_device_id: usize, pwoc: *mut WaveOutCapsW, cbwoc: u32) -> u32;
    }

    let mut out = Vec::new();
    let count = unsafe { waveOutGetNumDevs() }.min(64);
    for i in 0..count {
        let mut caps = WaveOutCapsW {
            w_mid: 0,
            w_pid: 0,
            v_driver_version: 0,
            sz_pname: [0u16; 32],
            dw_formats: 0,
            w_channels: 0,
            w_reserved1: 0,
            dw_support: 0,
        };
        let res = unsafe {
            waveOutGetDevCapsW(
                i as usize,
                &mut caps as *mut WaveOutCapsW,
                std::mem::size_of::<WaveOutCapsW>() as u32,
            )
        };
        if res == 0 {
            let len = caps.sz_pname.iter().position(|&c| c == 0).unwrap_or(caps.sz_pname.len());
            let name = sanitize_device_name(&String::from_utf16_lossy(&caps.sz_pname[..len]));
            if !name.is_empty() && !out.iter().any(|d: &AudioOutput| d.id == name) {
                out.push(AudioOutput {
                    id: name.clone(),
                    name,
                });
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
pub fn list_audio_outputs() -> Vec<AudioOutput> {
    let mut out = Vec::new();
    if let Ok(o) = std::process::Command::new("pactl").args(["list", "short", "sinks"]).output() {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if let Some(name) = cols.get(1) {
                let name = sanitize_device_name(name);
                if !name.is_empty() {
                    out.push(AudioOutput {
                        id: name.clone(),
                        name,
                    });
                }
            }
        }
    }
    out
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn list_audio_outputs() -> Vec<AudioOutput> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_device_names_and_handles_overrides() {
        assert_eq!(sanitize_device_name("  Headphones (USB)\r\n "), "Headphones (USB)");
        assert_eq!(effective_device_for_tab("t1", ""), "");
        assert_eq!(effective_device_for_tab("t1", "Speakers (Realtek)"), "Speakers (Realtek)");
        set_tab_override("t1", "Headphones (USB)");
        assert_eq!(effective_device_for_tab("t1", "Speakers (Realtek)"), "Headphones (USB)");
        clear_tab_override("t1");
        assert_eq!(effective_device_for_tab("t1", "Speakers (Realtek)"), "Speakers (Realtek)");
    }

    #[test]
    fn sink_script_safely_encodes_device_labels() {
        let reset = build_set_sink_script("");
        assert!(reset.contains("var target = \"\";"));
        let tricky = build_set_sink_script("Speaker \"Pro\"; alert(1)");
        assert!(tricky.contains("Speaker \\\"Pro\\\"; alert(1)"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn route_script_carries_the_device_safely() {
        let js = build_route_script("tok", "Speaker \"Pro\"; alert(1) __MOON_TOKEN__");
        assert!(js.contains(r#"(window, "tok", "Speaker \"Pro\"; alert(1) __MOON_TOKEN__");"#));
        assert!(build_route_script("tok", "").contains(r#"(window, "tok", "");"#));
        assert!(build_route_call("tok", Some("A \"B\"")).ends_with(r#"("tok", 'set', "A \"B\"")"#));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn device_choice_is_allowed_without_touching_other_settings() {
        let root = std::env::temp_dir().join(format!("moon-audio-{}", uuid::Uuid::new_v4()));
        let file = |profile: &str| root.join("EBWebView").join(profile).join("Preferences");
        let read = |profile: &str| serde_json::from_slice::<serde_json::Value>(&std::fs::read(file(profile)).unwrap()).unwrap();
        let (browsing, moved, private) = ("WV2Profile_browsing", "WV2Profile_container-work", "WV2Profile_incognito");

        // New profile
        allow_device_choice(&root);
        assert_eq!(read(browsing), serde_json::json!({"profile": {"default_content_setting_values": {"speaker_selection": 1}}}));

        // Existing profiles keep everything else; private ones are left alone
        let old = r#"{"a":[1.5],"profile":{"name":"x","default_content_setting_values":{"cookies":4}}}"#;
        for p in [browsing, moved, private] {
            std::fs::create_dir_all(file(p).parent().unwrap()).unwrap();
            std::fs::write(file(p), old).unwrap();
        }
        allow_device_choice(&root);
        for p in [browsing, moved] {
            assert_eq!(
                read(p),
                serde_json::json!({"a": [1.5], "profile": {"name": "x", "default_content_setting_values": {"cookies": 4, "speaker_selection": 1}}})
            );
        }
        assert_eq!(std::fs::read(file(private)).unwrap(), old.as_bytes());

        // A file we cannot read is not touched
        std::fs::write(file(browsing), "not json").unwrap();
        allow_device_choice(&root);
        assert_eq!(std::fs::read(file(browsing)).unwrap(), b"not json");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn tab_state_reports_what_the_user_must_know() {
        let f = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(combine_route_states(None, &[]), "idle");
        assert_eq!(combine_route_states(Some("ok"), &f(&["blocked-quiet", "ok"])), "ok");
        assert_eq!(combine_route_states(Some("ok"), &f(&["blocked"])), "embedded");
        assert_eq!(combine_route_states(Some("missing"), &f(&["blocked"])), "missing");
        assert_eq!(combine_route_states(Some("unsupported"), &[]), "insecure");
        assert_eq!(combine_route_states(Some("blocked-quiet"), &[]), "blocked");
    }

    #[test]
    fn enumerates_playback_devices_without_panic() {
        let _ = list_audio_outputs();
    }
}
