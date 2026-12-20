//! Gaming Hub and AI Hub back ends.
//!
//! Gaming: public, account-free APIs (GamerPower giveaways, CheapShark deals), fetched only
//! while the Gaming Hub page is open, cached for 30 minutes. No cookies, no IDs are sent.
//! AI: detects local AI tools on this machine, downloads official installers only after the
//! user confirms (allowlisted HTTPS hosts), and talks to a local Ollama on 127.0.0.1.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GameItem {
    pub title: String,
    pub url: String,
    pub image: String,
    pub store: String,
    pub price: String,
    pub normal_price: String,
    pub savings: u32,
    pub rating: String,
    pub ends: String,
    pub platforms: String,
}

static GAME_CACHE: once_cell::sync::Lazy<Mutex<HashMap<String, (Instant, Vec<GameItem>)>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(HashMap::new()));
static STORES: once_cell::sync::Lazy<Mutex<HashMap<String, String>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(HashMap::new()));

async fn read_json(r: reqwest::Response) -> Result<serde_json::Value, String> {
    let bytes = r.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("Reply too large.".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn https_only(u: &str) -> String {
    if u.starts_with("https://") && !u.contains(char::is_whitespace) {
        u.to_string()
    } else {
        String::new()
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("MoonBrowser")
        .build()
        .map_err(|e| e.to_string())
}

async fn cheapshark_stores(c: &reqwest::Client) -> HashMap<String, String> {
    {
        let s = STORES.lock().unwrap();
        if !s.is_empty() {
            return s.clone();
        }
    }
    let mut map = HashMap::new();
    if let Ok(r) = c.get("https://www.cheapshark.com/api/1.0/stores").send().await {
        if let Ok(v) = read_json(r).await {
            for s in v.as_array().cloned().unwrap_or_default() {
                let id = s.get("storeID").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let name = s.get("storeName").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if !id.is_empty() {
                    map.insert(id, name);
                }
            }
        }
    }
    *STORES.lock().unwrap() = map.clone();
    map
}

/// kind: "free" | "deals" | "top" | "new"
pub async fn gaming_feed(kind: &str) -> Result<Vec<GameItem>, String> {
    let kind = match kind {
        "free" | "deals" | "top" | "new" => kind,
        _ => "free",
    };
    if let Some((at, items)) = GAME_CACHE.lock().unwrap().get(kind) {
        if at.elapsed() < Duration::from_secs(1800) {
            return Ok(items.clone());
        }
    }
    let c = client()?;
    let mut out = Vec::new();
    if kind == "free" {
        let r = c
            .get("https://www.gamerpower.com/api/giveaways?type=game&sort-by=date")
            .send()
            .await
            .map_err(|e| format!("Could not reach GamerPower: {}", e))?;
        let v: serde_json::Value = read_json(r).await.map_err(|_| "GamerPower sent an unexpected reply.".to_string())?;
        for g in v.as_array().cloned().unwrap_or_default().into_iter().take(40) {
            let s = |k: &str| g.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let url = https_only(&s("open_giveaway_url"));
            if url.is_empty() {
                continue;
            }
            out.push(GameItem {
                title: s("title"),
                url,
                image: https_only(&s("thumbnail")),
                store: s("platforms"),
                price: "Free".into(),
                normal_price: s("worth"),
                savings: 100,
                ends: s("end_date"),
                platforms: s("platforms"),
                ..Default::default()
            });
        }
    } else {
        let stores = cheapshark_stores(&c).await;
        let query = match kind {
            "top" => "sortBy=Metacritic&metacritic=80&onSale=1",
            "new" => "sortBy=Release&onSale=1",
            _ => "sortBy=Deal%20Rating&onSale=1",
        };
        let url = format!("https://www.cheapshark.com/api/1.0/deals?pageSize=36&{}", query);
        let r = c.get(&url).send().await.map_err(|e| format!("Could not reach CheapShark: {}", e))?;
        let v: serde_json::Value = read_json(r).await.map_err(|_| "CheapShark sent an unexpected reply.".to_string())?;
        for d in v.as_array().cloned().unwrap_or_default() {
            let s = |k: &str| d.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let deal = s("dealID");
            if deal.is_empty() || !deal.chars().all(|c| c.is_ascii_alphanumeric() || "%+/=._-".contains(c)) {
                continue;
            }
            let savings = s("savings").parse::<f64>().unwrap_or(0.0).round().clamp(0.0, 100.0) as u32;
            let meta = s("metacriticScore");
            let rating = if meta != "0" && !meta.is_empty() {
                format!("Metacritic {}", meta)
            } else {
                s("steamRatingText")
            };
            out.push(GameItem {
                title: s("title"),
                url: format!("https://www.cheapshark.com/redirect?dealID={}", deal),
                image: https_only(&s("thumb")),
                store: stores.get(&s("storeID")).cloned().unwrap_or_default(),
                price: format!("${}", s("salePrice")),
                normal_price: format!("${}", s("normalPrice")),
                savings,
                rating,
                ..Default::default()
            });
        }
    }
    GAME_CACHE.lock().unwrap().insert(kind.to_string(), (Instant::now(), out.clone()));
    Ok(out)
}

// --- AI Hub ---

#[derive(Debug, Clone, Serialize)]
pub struct AiTool {
    pub id: String,
    pub name: String,
    pub description: String,
    pub url: String,
    pub running: bool,
    pub installed: bool,
    pub can_install: bool,
    pub homepage: String,
}

struct ToolDef {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    port: u16,
    probe: &'static str,
    homepage: &'static str,
    installer: Option<&'static str>,
}

const TOOLS: &[ToolDef] = &[
    ToolDef {
        id: "ollama",
        name: "Ollama",
        description: "Run open models (Llama, Qwen, Gemma, Mistral...) locally. Powers the built-in AI chat.",
        port: 11434,
        probe: "/api/version",
        homepage: "https://ollama.com/download",
        installer: Some("https://ollama.com/download/OllamaSetup.exe"),
    },
    ToolDef {
        id: "comfyui",
        name: "ComfyUI",
        description: "Node-based image and video generation (Stable Diffusion, Flux...).",
        port: 8000,
        probe: "/system_stats",
        homepage: "https://www.comfy.org/download",
        installer: Some("https://download.comfy.org/windows/nsis/x64"),
    },
    ToolDef {
        id: "comfyui_portable",
        name: "ComfyUI (portable / manual)",
        description: "ComfyUI started from the portable package or the command line.",
        port: 8188,
        probe: "/system_stats",
        homepage: "https://github.com/comfyanonymous/ComfyUI#installing",
        installer: None,
    },
    ToolDef {
        id: "lmstudio",
        name: "LM Studio",
        description: "Desktop app to discover, download and run local language models.",
        port: 1234,
        probe: "/v1/models",
        homepage: "https://lmstudio.ai/download",
        installer: None,
    },
    ToolDef {
        id: "openwebui",
        name: "Open WebUI",
        description: "Chat interface for Ollama and other local models.",
        port: 8080,
        probe: "/health",
        homepage: "https://docs.openwebui.com/",
        installer: None,
    },
    ToolDef {
        id: "sdwebui",
        name: "Stable Diffusion WebUI / Forge",
        description: "Image generation web interface (AUTOMATIC1111, Forge, Fooocus...).",
        port: 7860,
        probe: "/",
        homepage: "https://github.com/lllyasviel/stable-diffusion-webui-forge",
        installer: None,
    },
];

fn local_installed(id: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        let la = dirs::data_local_dir().unwrap_or_default();
        let candidates: Vec<std::path::PathBuf> = match id {
            "ollama" => vec![la.join("Programs").join("Ollama").join("ollama.exe")],
            "comfyui" => vec![la.join("Programs").join("@comfyorgcomfyui-electron").join("ComfyUI.exe")],
            "lmstudio" => vec![
                la.join("Programs").join("LM Studio").join("LM Studio.exe"),
                la.join("Programs").join("lm-studio").join("LM Studio.exe"),
            ],
            _ => vec![],
        };
        if candidates.iter().any(|p| p.is_file()) {
            return true;
        }
        let aid = ai_dir();
        let dir_hints: &[&str] = match id {
            "ollama" => &["ollama", "Ollama"],
            "comfyui" | "comfyui_portable" => &["ComfyUI", "comfyui", "ComfyUI_windows_portable"],
            "lmstudio" => &["LM Studio", "lmstudio", "lm-studio"],
            "openwebui" => &["open-webui", "openwebui"],
            "sdwebui" => &["stable-diffusion-webui-forge", "sd-webui-forge", "sdwebui", "webui"],
            _ => &[],
        };
        dir_hints.iter().any(|d| aid.join(d).exists())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let bins: &[&str] = match id {
            "ollama" => &["/usr/local/bin/ollama", "/usr/bin/ollama"],
            "lmstudio" => &["/usr/bin/lm-studio"],
            _ => &[],
        };
        bins.iter().any(|p| std::path::Path::new(p).is_file())
    }
}

pub async fn detect_ai_tools() -> Vec<AiTool> {
    let c = reqwest::Client::builder()
        .timeout(Duration::from_millis(900))
        .no_proxy()
        .build()
        .ok();
    let mut out = Vec::new();
    for t in TOOLS {
        let url = format!("http://127.0.0.1:{}", t.port);
        let running = match &c {
            Some(c) => c.get(format!("{}{}", url, t.probe)).send().await.map(|r| r.status().as_u16() < 500).unwrap_or(false),
            None => false,
        };
        let installed = running || local_installed(t.id);
        out.push(AiTool {
            id: t.id.into(),
            name: t.name.into(),
            description: t.description.into(),
            url: if t.id == "ollama" { String::new() } else { format!("{}/", url) },
            running,
            installed,
            can_install: cfg!(target_os = "windows") && t.installer.is_some(),
            homepage: t.homepage.into(),
        });
    }
    out
}

pub fn ai_dir() -> std::path::PathBuf {
    crate::state::data_dir().join("ai")
}

fn allowed_installer_host(h: &str) -> bool {
    let h = h.to_ascii_lowercase();
    const EXACT: &[&str] = &[
        "ollama.com",
        "github.com",
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com",
        "download.comfy.org",
    ];
    EXACT.contains(&h.as_str()) || h.ends_with(".todesktop.com") || h.ends_with(".comfy.org")
}

/// Download an official installer into the AI folder and start it (Windows). Progress is sent
/// as "ai-install-progress". The installer shows its own window and permission prompt.
pub async fn install_tool(app: AppHandle, id: String) -> Result<String, String> {
    let t = TOOLS.iter().find(|t| t.id == id).ok_or("Unknown tool.")?;
    let Some(src) = t.installer else {
        return Err(format!("Install {} from its official page: {}", t.name, t.homepage));
    };
    if !cfg!(target_os = "windows") {
        return Err(format!("Install {} from its official page: {}", t.name, t.homepage));
    }
    let c = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let ok = a.url().scheme() == "https" && a.url().host_str().map(allowed_installer_host).unwrap_or(false);
            if a.previous().len() > 8 || !ok {
                a.error("redirect to an unexpected host")
            } else {
                a.follow()
            }
        }))
        .timeout(Duration::from_secs(1800))
        .user_agent("MoonBrowser")
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = c.get(src).send().await.map_err(|e| format!("Download failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed ({}).", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let dir = ai_dir().join("installers");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(format!("{}-setup.exe", t.id));
    let mut file = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
    let mut got: u64 = 0;
    let mut last = Instant::now() - Duration::from_secs(1);
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        use std::io::Write;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        got += chunk.len() as u64;
        if got > 4 * 1024 * 1024 * 1024 {
            return Err("Installer is unexpectedly large.".into());
        }
        if last.elapsed() > Duration::from_millis(300) {
            last = Instant::now();
            let _ = app.emit("ai-install-progress", serde_json::json!({ "id": t.id, "received": got, "total": total }));
        }
    }
    drop(file);
    let _ = app.emit("ai-install-progress", serde_json::json!({ "id": t.id, "received": got, "total": got, "done": true }));
    #[cfg(target_os = "windows")]
    {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let f = HSTRING::from(dest.as_os_str());
        let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), &f, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if (r.0 as isize) <= 32 {
            return Err("The installer could not be started.".into());
        }
    }
    Ok(format!("{} installer started. Follow its window to finish.", t.name))
}

fn valid_model_name(m: &str) -> bool {
    !m.is_empty() && m.len() <= 120 && m.chars().all(|c| c.is_ascii_alphanumeric() || ":._-/".contains(c))
}

fn ollama_client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder().timeout(timeout).no_proxy().build().map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct OllamaModel {
    pub name: String,
    pub size: u64,
}

pub async fn ollama_models() -> Result<Vec<OllamaModel>, String> {
    let c = ollama_client(Duration::from_secs(5))?;
    let v: serde_json::Value = c
        .get("http://127.0.0.1:11434/api/tags")
        .send()
        .await
        .map_err(|_| "Ollama is not running.".to_string())
        .map(read_json)?
        .await
        .map_err(|e| e.to_string())?;
    Ok(v.get("models")
        .and_then(|m| m.as_array())
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|m| OllamaModel {
            name: m.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            size: m.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
        })
        .filter(|m| !m.name.is_empty())
        .collect())
}

async fn stream_ndjson(
    resp: reqwest::Response,
    mut on_line: impl FnMut(serde_json::Value) -> bool,
) -> Result<(), String> {
    let mut resp = resp;
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        buf.extend_from_slice(&chunk);
        while let Some(nl) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=nl).collect();
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&line) {
                if !on_line(v) {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

pub async fn ollama_pull(app: AppHandle, model: String) -> Result<(), String> {
    if !valid_model_name(&model) {
        return Err("Invalid model name.".into());
    }
    let c = ollama_client(Duration::from_secs(6 * 3600))?;
    let resp = c
        .post("http://127.0.0.1:11434/api/pull")
        .header("Content-Type", "application/json")
        .body(serde_json::json!({ "model": model, "stream": true }).to_string())
        .send()
        .await
        .map_err(|_| "Ollama is not running. Start Ollama first.".to_string())?;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut err: Option<String> = None;
    stream_ndjson(resp, |v| {
        if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
            err = Some(e.to_string());
            return false;
        }
        let status = v.get("status").and_then(|s| s.as_str()).unwrap_or("").to_string();
        if last.elapsed() > Duration::from_millis(300) || status == "success" {
            last = Instant::now();
            let _ = app.emit(
                "ai-pull-progress",
                serde_json::json!({
                    "model": model,
                    "status": status,
                    "completed": v.get("completed").and_then(|x| x.as_u64()).unwrap_or(0),
                    "total": v.get("total").and_then(|x| x.as_u64()).unwrap_or(0),
                }),
            );
        }
        true
    })
    .await?;
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// Stream a chat reply from the local model as "ai-chat-chunk" events.
pub async fn ollama_chat(app: AppHandle, request_id: String, model: String, messages: Vec<ChatMessage>) -> Result<(), String> {
    if !valid_model_name(&model) {
        return Err("Invalid model name.".into());
    }
    let msgs: Vec<ChatMessage> = messages
        .into_iter()
        .filter(|m| matches!(m.role.as_str(), "user" | "assistant" | "system"))
        .rev()
        .take(40)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let c = ollama_client(Duration::from_secs(900))?;
    let resp = c
        .post("http://127.0.0.1:11434/api/chat")
        .header("Content-Type", "application/json")
        .body(serde_json::json!({ "model": model, "messages": msgs, "stream": true }).to_string())
        .send()
        .await
        .map_err(|_| "Ollama is not running. Start Ollama first.".to_string())?;
    let mut err: Option<String> = None;
    stream_ndjson(resp, |v| {
        if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
            err = Some(e.to_string());
            return false;
        }
        let text = v.get("message").and_then(|m| m.get("content")).and_then(|c| c.as_str()).unwrap_or("");
        let done = v.get("done").and_then(|d| d.as_bool()).unwrap_or(false);
        let _ = app.emit("ai-chat-chunk", serde_json::json!({ "id": request_id, "text": text, "done": done }));
        !done
    })
    .await?;
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_hosts_are_allowlisted() {
        assert!(allowed_installer_host("ollama.com"));
        assert!(allowed_installer_host("release-assets.githubusercontent.com"));
        assert!(allowed_installer_host("download.comfy.org"));
        assert!(!allowed_installer_host("evil.com"));
        assert!(!allowed_installer_host("ollama.com.evil.com"));
    }

    #[test]
    fn model_names_are_validated() {
        assert!(valid_model_name("llama3.2:3b"));
        assert!(valid_model_name("hf.co/user/model:Q4_K_M"));
        assert!(!valid_model_name("a b"));
        assert!(!valid_model_name("x;rm -rf"));
        assert!(!valid_model_name(""));
    }

    #[test]
    fn only_https_links_pass() {
        assert_eq!(https_only("https://a.example/x"), "https://a.example/x");
        assert_eq!(https_only("http://a.example/x"), "");
        assert_eq!(https_only("javascript:alert(1)"), "");
    }
}


#[derive(Debug, Clone, Serialize)]
pub struct LocalModelFile {
    pub name: String,
    pub rel_path: String,
    pub format: String,
    pub size_bytes: u64,
}

pub fn ai_models_dir() -> std::path::PathBuf {
    ai_dir().join("models")
}

/// Bounded recursive scan of the dedicated AI folder for local .gguf / .safetensors model files.
/// Zero startup cost: only invoked on demand when the user opens AI Hub.
pub fn scan_local_models_in_dir(root: &std::path::Path) -> Vec<LocalModelFile> {
    const MAX_DEPTH: usize = 3;
    const MAX_FILES: usize = 200;
    let mut out = Vec::new();
    if !root.is_dir() {
        return out;
    }
    let mut stack: Vec<(std::path::PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if out.len() >= MAX_FILES {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if out.len() >= MAX_FILES {
                break;
            }
            let p = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if ext != "gguf" && ext != "safetensors" {
                continue;
            }
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("model")
                .to_string();
            let rel_path = p
                .strip_prefix(root)
                .ok()
                .and_then(|r| r.to_str())
                .unwrap_or(&name)
                .replace(std::path::MAIN_SEPARATOR, "/");
            out.push(LocalModelFile {
                name,
                rel_path,
                format: ext.to_ascii_uppercase(),
                size_bytes: meta.len(),
            });
        }
    }
    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    out
}

pub fn scan_local_models() -> Vec<LocalModelFile> {
    scan_local_models_in_dir(&ai_dir())
}

/// Launch an installed allowlisted local AI tool binary directly (zero shell invocation).
pub fn launch_tool(id: &str) -> Result<String, String> {
    let t = TOOLS.iter().find(|t| t.id == id).ok_or("Unknown tool.")?;
    #[cfg(target_os = "windows")]
    {
        let la = dirs::data_local_dir().unwrap_or_default();
        let aid = ai_dir();
        let candidates: Vec<std::path::PathBuf> = match id {
            "ollama" => vec![
                la.join("Programs").join("Ollama").join("ollama app.exe"),
                la.join("Programs").join("Ollama").join("ollama.exe"),
            ],
            "comfyui" => vec![
                la.join("Programs").join("@comfyorgcomfyui-electron").join("ComfyUI.exe"),
                aid.join("ComfyUI").join("ComfyUI.exe"),
            ],
            "lmstudio" => vec![
                la.join("Programs").join("LM Studio").join("LM Studio.exe"),
                la.join("Programs").join("lm-studio").join("LM Studio.exe"),
            ],
            _ => vec![],
        };
        if let Some(exe) = candidates.into_iter().find(|p| p.is_file()) {
            std::process::Command::new(&exe)
                .spawn()
                .map_err(|e| format!("Could not launch {}: {}", t.name, e))?;
            return Ok(format!("Launched {}", t.name));
        }
    }
    Err(format!("{} is not installed as a desktop executable. Open the AI folder or its official page.", t.name))
}

/// Validate a user-added custom AI Hub shortcut (localhost HTTP(S) URLs only — blocks javascript:/data:/file: and shell injection).
pub fn validate_custom_ai_shortcut(name: &str, url: &str) -> Result<(String, String), String> {
    let clean_name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect();
    if clean_name.is_empty() {
        return Err("Shortcut name is required.".into());
    }
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 256 || trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid shortcut URL.".into());
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| "Shortcut must be a valid http(s) localhost URL.".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("Only http:// or https:// localhost URLs are allowed.".into());
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if host != "127.0.0.1" && host != "localhost" && host != "[::1]" {
        return Err("Custom AI Hub shortcuts are restricted to localhost (127.0.0.1 / localhost).".into());
    }
    Ok((clean_name, parsed.to_string()))
}

#[cfg(test)]
mod ai_hub_tests {
    use super::*;

    #[test]
    fn allowed_installer_host_enforces_strict_allowlist() {
        assert!(allowed_installer_host("ollama.com"));
        assert!(allowed_installer_host("download.comfy.org"));
        assert!(allowed_installer_host("objects.githubusercontent.com"));
        assert!(!allowed_installer_host("evil-ollama.com"));
        assert!(!allowed_installer_host("example.com"));
    }

    #[test]
    fn tools_catalog_has_official_https_urls_only() {
        for t in TOOLS {
            assert!(t.homepage.starts_with("https://"), "homepage must be https: {}", t.id);
            if let Some(inst) = t.installer {
                assert!(inst.starts_with("https://"), "installer must be https: {}", t.id);
                let parsed = reqwest::Url::parse(inst).expect("valid installer url");
                assert!(
                    allowed_installer_host(parsed.host_str().unwrap_or("")),
                    "installer host not allowlisted: {}",
                    inst
                );
            }
        }
    }

    #[test]
    fn scan_local_models_in_dir_finds_gguf_and_safetensors_and_caps_depth() {
        let tmp = std::env::temp_dir().join(format!("moon_ai_scan_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let models = tmp.join("models");
        let deep = models.join("a").join("b").join("c").join("d");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(models.join("qwen.gguf"), b"12345").unwrap();
        std::fs::write(models.join("flux.safetensors"), b"1234567").unwrap();
        std::fs::write(models.join("readme.txt"), b"ignore").unwrap();
        std::fs::write(deep.join("too_deep.gguf"), b"123").unwrap();

        let found = scan_local_models_in_dir(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "flux.safetensors");
        assert_eq!(found[0].format, "SAFETENSORS");
        assert_eq!(found[1].name, "qwen.gguf");
        assert_eq!(found[1].format, "GGUF");
    }

    #[test]
    fn validate_custom_ai_shortcut_allows_localhost_and_blocks_unsafe_schemes() {
        let ok = validate_custom_ai_shortcut("My WebUI", "http://127.0.0.1:8080/chat").unwrap();
        assert_eq!(ok.0, "My WebUI");
        assert_eq!(ok.1, "http://127.0.0.1:8080/chat");
        assert!(validate_custom_ai_shortcut("Local", "http://localhost:3000").is_ok());
        assert!(validate_custom_ai_shortcut("Bad1", "javascript:alert(1)").is_err());
        assert!(validate_custom_ai_shortcut("Bad2", "file:///C:/Windows/cmd.exe").is_err());
        assert!(validate_custom_ai_shortcut("Remote", "https://evil.example.com/").is_err());
        assert!(validate_custom_ai_shortcut("   ", "http://127.0.0.1:8080").is_err());
    }
}
