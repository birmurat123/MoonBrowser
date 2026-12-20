//! Cross-platform audio output device enumeration & per-tab/global routing.
//!
//! * Windows: enumerates active audio playback endpoints directly via Win32 `winmm.dll`
//!   (`waveOutGetNumDevs` / `waveOutGetDevCapsW`, <1 ms, zero COM overhead) and routes tab media
//!   output using `HTMLMediaElement.prototype.setSinkId` matched by device label.
//! * Linux: enumerates PulseAudio / PipeWire sinks via `pactl list short sinks`.
//! * `""` (System default) incurs zero script injection overhead.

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

    #[test]
    fn enumerates_playback_devices_without_panic() {
        let _ = list_audio_outputs();
    }
}
