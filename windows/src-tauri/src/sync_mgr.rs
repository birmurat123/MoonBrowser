use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL};
use base64::Engine as _;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use zeroize::Zeroize;

use crate::state::{is_blocked_navigation_scheme, unix_now, Bookmark, TabMeta};
use crate::vault::VaultEntry;
use crate::SharedState;

pub const REQ_AAD: &[u8] = b"moonsync-v1-req";
pub const RESP_AAD: &[u8] = b"moonsync-v1-resp";
const MAX_HTTP_BODY_BYTES: usize = 8 * 1024 * 1024; // 8 MiB safety cap
const SESSION_TIMEOUT_SECS: u64 = 180;
pub const LAN_DISCOVERY_PORT: u16 = 47921;
const BEACON_MAX_SKEW_SECS: i64 = 120;
const DISCOVERY_INTERVAL_MS: u64 = 2000;
const PEER_STALE_SECS: i64 = 8;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SyncBookmark {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SyncTab {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SyncBundle {
    pub version: u32,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub bookmarks: Vec<SyncBookmark>,
    #[serde(default)]
    pub passwords: Vec<VaultEntry>,
    #[serde(default)]
    pub tabs: Vec<SyncTab>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncRequestEnvelope {
    pub token: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncResponseEnvelope {
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncSessionInfo {
    pub active: bool,
    pub qr_uri: String,
    pub pairing_code: String,
    pub lan_ip: String,
    pub port: u16,
    pub expires_at: i64,
    pub include_bookmarks: bool,
    pub include_passwords: bool,
    pub include_tabs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatusEvent {
    pub status: String, // "listening" | "completed" | "stopped" | "error"
    pub message: String,
    pub bookmarks_added: usize,
    pub passwords_added: usize,
    pub tabs_added: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct SyncOptions {
    pub include_bookmarks: bool,
    pub include_passwords: bool,
    pub include_tabs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedPeer {
    pub device_id: String,
    pub device_name: String,
    pub shared_key_b64: String,
    pub last_synced_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedPeerPublic {
    pub device_id: String,
    pub device_name: String,
    pub last_synced_at: i64,
    pub discovered_ip: Option<String>,
    pub discovered_port: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPeerStore {
    pub local_device_id: String,
    #[serde(default)]
    pub lan_discovery_enabled: bool,
    #[serde(default)]
    pub peers: Vec<PairedPeer>,
}

impl Default for SyncPeerStore {
    fn default() -> Self {
        Self {
            local_device_id: uuid::Uuid::new_v4().to_string(),
            lan_discovery_enabled: false,
            peers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPeer {
    pub device_id: String,
    pub device_name: String,
    pub lan_ip: String,
    pub sync_port: u16,
    pub last_seen_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPeersSnapshot {
    pub lan_discovery_enabled: bool,
    pub discovery_active: bool,
    pub peers: Vec<PairedPeerPublic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncBeacon {
    pub v: u8,
    pub device_id: String,
    pub device_name: String,
    pub sync_port: u16,
    pub ts: i64,
    pub mac_b64: String,
}

pub struct ActiveSyncHandle {
    pub info: SyncSessionInfo,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
pub struct LocalSyncManager {
    active: Mutex<Option<ActiveSyncHandle>>,
    discovery_shutdown: Mutex<Option<oneshot::Sender<()>>>,
    discovered: Mutex<Vec<DiscoveredPeer>>,
}

impl LocalSyncManager {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
            discovery_shutdown: Mutex::new(None),
            discovered: Mutex::new(Vec::new()),
        }
    }

    pub fn current_info(&self) -> Option<SyncSessionInfo> {
        self.active.lock().unwrap().as_ref().map(|h| h.info.clone())
    }

    pub fn is_discovery_active(&self) -> bool {
        self.discovery_shutdown.lock().unwrap().is_some()
    }

    pub fn stop_discovery(&self) {
        if let Some(tx) = self.discovery_shutdown.lock().unwrap().take() {
            let _ = tx.send(());
        }
        self.discovered.lock().unwrap().clear();
    }

    pub fn stop(&self) {
        if let Some(mut handle) = self.active.lock().unwrap().take() {
            if let Some(tx) = handle.shutdown_tx.take() {
                let _ = tx.send(());
            }
        }
        self.stop_discovery();
    }
}

fn peer_store_path() -> std::path::PathBuf {
    crate::state::data_dir().join("sync_peers.json")
}

pub fn load_peer_store() -> SyncPeerStore {
    let path = peer_store_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<SyncPeerStore>(&raw) {
            if parsed.local_device_id.trim().is_empty() {
                parsed.local_device_id = uuid::Uuid::new_v4().to_string();
            }
            return parsed;
        }
    }
    SyncPeerStore::default()
}

pub fn save_peer_store(store: &SyncPeerStore) -> Result<(), String> {
    let path = peer_store_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k_pad = [0u8; BLOCK];
    if key.len() > BLOCK {
        let mut h = Sha256::new();
        h.update(key);
        let digest = h.finalize();
        k_pad[..32].copy_from_slice(&digest);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= k_pad[i];
        opad[i] ^= k_pad[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let out = outer.finalize();
    let mut result = [0u8; 32];
    result.copy_from_slice(&out);
    k_pad.zeroize();
    ipad.zeroize();
    opad.zeroize();
    result
}

fn beacon_payload(v: u8, device_id: &str, device_name: &str, sync_port: u16, ts: i64) -> String {
    format!("moonsync-beacon-v{}|{}|{}|{}|{}", v, device_id, device_name, sync_port, ts)
}

pub fn sign_beacon(
    device_id: &str,
    device_name: &str,
    sync_port: u16,
    ts: i64,
    shared_key: &[u8; 32],
) -> SyncBeacon {
    let payload = beacon_payload(1, device_id, device_name, sync_port, ts);
    let tag = hmac_sha256(shared_key, payload.as_bytes());
    SyncBeacon {
        v: 1,
        device_id: device_id.to_string(),
        device_name: device_name.to_string(),
        sync_port,
        ts,
        mac_b64: B64URL.encode(tag),
    }
}

pub fn verify_beacon(beacon: &SyncBeacon, shared_key: &[u8; 32], now_ts: i64) -> bool {
    if beacon.v != 1 || beacon.device_id.trim().is_empty() || beacon.device_name.len() > 128 {
        return false;
    }
    if beacon.ts <= 0 || now_ts.abs_diff(beacon.ts) > BEACON_MAX_SKEW_SECS as u64 {
        return false;
    }
    let Ok(provided) = B64URL.decode(beacon.mac_b64.as_bytes()) else {
        return false;
    };
    if provided.len() != 32 {
        return false;
    }
    let payload = beacon_payload(
        beacon.v,
        &beacon.device_id,
        &beacon.device_name,
        beacon.sync_port,
        beacon.ts,
    );
    let expected = hmac_sha256(shared_key, payload.as_bytes());
    constant_time_eq(&provided, &expected)
}

fn is_private_lan_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 10
        || o[0] == 127
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 172 && (16..=31).contains(&o[1]))
}

pub fn peers_snapshot(state: &SharedState) -> SyncPeersSnapshot {
    let store = load_peer_store();
    let now = unix_now();
    let mut disc = state.local_sync.discovered.lock().unwrap();
    disc.retain(|d| now - d.last_seen_at <= PEER_STALE_SECS);
    let peers = store
        .peers
        .iter()
        .map(|p| {
            let found = disc.iter().find(|d| d.device_id == p.device_id);
            PairedPeerPublic {
                device_id: p.device_id.clone(),
                device_name: p.device_name.clone(),
                last_synced_at: p.last_synced_at,
                discovered_ip: found.map(|d| d.lan_ip.clone()),
                discovered_port: found.map(|d| d.sync_port),
            }
        })
        .collect();
    SyncPeersSnapshot {
        lan_discovery_enabled: store.lan_discovery_enabled,
        discovery_active: state.local_sync.is_discovery_active(),
        peers,
    }
}

pub fn set_lan_discovery_enabled(state: &SharedState, enabled: bool) -> Result<SyncPeersSnapshot, String> {
    let mut store = load_peer_store();
    store.lan_discovery_enabled = enabled;
    save_peer_store(&store)?;
    if !enabled {
        state.local_sync.stop_discovery();
    }
    Ok(peers_snapshot(state))
}

pub fn forget_paired_peer(state: &SharedState, device_id: &str) -> Result<SyncPeersSnapshot, String> {
    let mut store = load_peer_store();
    store.peers.retain(|p| p.device_id != device_id);
    save_peer_store(&store)?;
    state.local_sync.discovered.lock().unwrap().retain(|d| d.device_id != device_id);
    Ok(peers_snapshot(state))
}

fn upsert_paired_peer(device_id: String, device_name: String, shared_key: &[u8; 32]) {
    let mut store = load_peer_store();
    let clean_id = if device_id.trim().is_empty() {
        uuid::Uuid::new_v4().to_string()
    } else {
        device_id.trim().to_string()
    };
    let clean_name = if device_name.trim().is_empty() {
        "MoonBrowser Device".to_string()
    } else {
        device_name.trim().chars().take(64).collect()
    };
    let key_b64 = B64URL.encode(shared_key);
    let now = unix_now();
    if let Some(existing) = store.peers.iter_mut().find(|p| p.device_id == clean_id) {
        existing.device_name = clean_name;
        existing.shared_key_b64 = key_b64;
        existing.last_synced_at = now;
    } else {
        store.peers.push(PairedPeer {
            device_id: clean_id,
            device_name: clean_name,
            shared_key_b64: key_b64,
            last_synced_at: now,
        });
    }
    let _ = save_peer_store(&store);
}

/// Start ephemeral LAN UDP discovery ONLY while the Sync panel is open and opt-in is enabled.
/// Drops the UDP socket immediately when stopped or when the Sync panel closes.
pub async fn start_lan_discovery(
    app: AppHandle,
    state: Arc<SharedState>,
) -> Result<SyncPeersSnapshot, String> {
    if state.is_ghost_window {
        return Err("LAN Peer Discovery is disabled inside Ghost Windows.".to_string());
    }
    state.local_sync.stop_discovery();
    let store = load_peer_store();
    if !store.lan_discovery_enabled {
        return Ok(peers_snapshot(&state));
    }

    let sock = UdpSocket::bind(("0.0.0.0", LAN_DISCOVERY_PORT))
        .or_else(|_| UdpSocket::bind("0.0.0.0:0"))
        .map_err(|e| format!("Failed to bind LAN discovery socket: {}", e))?;
    let _ = sock.set_broadcast(true);
    let _ = sock.set_nonblocking(true);

    let (tx, mut rx) = oneshot::channel::<()>();
    *state.local_sync.discovery_shutdown.lock().unwrap() = Some(tx);

    let state_bg = state.clone();
    let app_bg = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut poll_tick = tokio::time::interval(std::time::Duration::from_millis(120));
        let mut last_broadcast = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_millis(DISCOVERY_INTERVAL_MS))
            .unwrap_or_else(std::time::Instant::now);
        let mut buf = [0u8; 2048];

        loop {
            tokio::select! {
                _ = &mut rx => {
                    break;
                }
                _ = poll_tick.tick() => {
                    let st_store = load_peer_store();
                    if !st_store.lan_discovery_enabled {
                        break;
                    }
                    // Broadcast signed beacon every 2s per remembered peer (only peers with shared key can verify)
                    if last_broadcast.elapsed().as_millis() as u64 >= DISCOVERY_INTERVAL_MS {
                        last_broadcast = std::time::Instant::now();
                        let active_port = state_bg
                            .local_sync
                            .current_info()
                            .map(|i| i.port)
                            .unwrap_or(0);
                        let now_ts = unix_now();
                        for peer in &st_store.peers {
                            if let Ok(raw_key) = B64URL.decode(peer.shared_key_b64.as_bytes()) {
                                if raw_key.len() == 32 {
                                    let mut k = [0u8; 32];
                                    k.copy_from_slice(&raw_key);
                                    let beacon = sign_beacon(
                                        &st_store.local_device_id,
                                        "MoonBrowser PC",
                                        active_port,
                                        now_ts,
                                        &k,
                                    );
                                    k.zeroize();
                                    if let Ok(bytes) = serde_json::to_vec(&beacon) {
                                        let _ = sock.send_to(&bytes, ("255.255.255.255", LAN_DISCOVERY_PORT));
                                    }
                                }
                            }
                        }
                    }

                    // Drain incoming UDP packets without blocking
                    let mut changed = false;
                    while let Ok((n, addr)) = sock.recv_from(&mut buf) {
                        let std::net::SocketAddr::V4(v4) = addr else { continue; };
                        if !is_private_lan_ipv4(*v4.ip()) {
                            continue;
                        }
                        let Ok(beacon) = serde_json::from_slice::<SyncBeacon>(&buf[..n]) else {
                            continue;
                        };
                        if beacon.device_id == st_store.local_device_id {
                            continue;
                        }
                        let now_ts = unix_now();
                        let matched = st_store.peers.iter().find(|p| {
                            if p.device_id != beacon.device_id {
                                return false;
                            }
                            let Ok(raw_key) = B64URL.decode(p.shared_key_b64.as_bytes()) else {
                                return false;
                            };
                            if raw_key.len() != 32 {
                                return false;
                            }
                            let mut k = [0u8; 32];
                            k.copy_from_slice(&raw_key);
                            let ok = verify_beacon(&beacon, &k, now_ts);
                            k.zeroize();
                            ok
                        });
                        if matched.is_some() {
                            let mut disc = state_bg.local_sync.discovered.lock().unwrap();
                            if let Some(ex) = disc.iter_mut().find(|d| d.device_id == beacon.device_id) {
                                ex.lan_ip = v4.ip().to_string();
                                ex.sync_port = beacon.sync_port;
                                ex.last_seen_at = now_ts;
                                ex.device_name = beacon.device_name.clone();
                            } else {
                                disc.push(DiscoveredPeer {
                                    device_id: beacon.device_id.clone(),
                                    device_name: beacon.device_name.clone(),
                                    lan_ip: v4.ip().to_string(),
                                    sync_port: beacon.sync_port,
                                    last_seen_at: now_ts,
                                });
                            }
                            changed = true;
                        }
                    }

                    // Prune stale discovered peers
                    let now_ts = unix_now();
                    {
                        let mut disc = state_bg.local_sync.discovered.lock().unwrap();
                        let before = disc.len();
                        disc.retain(|d| now_ts - d.last_seen_at <= PEER_STALE_SECS);
                        if disc.len() != before {
                            changed = true;
                        }
                    }

                    if changed {
                        let snap = peers_snapshot(&state_bg);
                        let _ = app_bg.emit("local-sync-peers", snap);
                    }
                }
            }
        }
        // Dropping sock here closes the UDP socket completely (zero background listeners)
        drop(sock);
        *state_bg.local_sync.discovery_shutdown.lock().unwrap() = None;
        state_bg.local_sync.discovered.lock().unwrap().clear();
    });

    Ok(peers_snapshot(&state))
}

/// Discover active local LAN IPv4 without sending any network packets.
pub fn detect_lan_ipv4() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        // TEST-NET-1 non-routable IP; connect() on UDP only queries OS routing table (0 packets sent)
        if sock.connect("192.0.2.1:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip();
                if ip.is_ipv4() && !ip.is_loopback() {
                    return ip.to_string();
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

pub fn encrypt_bundle(bundle: &SyncBundle, key: &[u8; 32], aad: &[u8]) -> Result<(String, String), String> {
    let mut plaintext =
        serde_json::to_vec(bundle).map_err(|e| format!("Serialize sync bundle failed: {}", e))?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Invalid AES key".to_string())?;
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(
            nonce,
            Payload {
                msg: &plaintext,
                aad,
            },
        )
        .map_err(|_| "Sync encryption failed".to_string());
    plaintext.zeroize();
    let ct = ct?;
    Ok((B64.encode(nonce_bytes), B64.encode(ct)))
}

pub fn decrypt_bundle(
    nonce_b64: &str,
    ciphertext_b64: &str,
    key: &[u8; 32],
    aad: &[u8],
) -> Result<SyncBundle, String> {
    let nonce_bytes = B64
        .decode(nonce_b64.trim())
        .map_err(|_| "Invalid sync nonce".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("Invalid sync nonce length".to_string());
    }
    let ct = B64
        .decode(ciphertext_b64.trim())
        .map_err(|_| "Invalid sync ciphertext".to_string())?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Invalid AES key".to_string())?;
    let mut pt = cipher
        .decrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload { msg: &ct, aad },
        )
        .map_err(|_| "Decryption failed — pairing key mismatch or tampered data.".to_string())?;
    let parsed = serde_json::from_slice::<SyncBundle>(&pt)
        .map_err(|e| format!("Invalid sync bundle JSON: {}", e));
    pt.zeroize();
    parsed
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn build_local_bundle(state: &SharedState, opts: SyncOptions) -> SyncBundle {
    let bookmarks = if opts.include_bookmarks {
        state
            .bookmarks
            .lock()
            .unwrap()
            .iter()
            .filter(|b| b.url.starts_with("http://") || b.url.starts_with("https://"))
            .map(|b| SyncBookmark {
                title: b.title.clone(),
                url: b.url.clone(),
                created_at: b.created_at,
            })
            .collect()
    } else {
        Vec::new()
    };

    let passwords = if opts.include_passwords {
        state
            .vault
            .lock()
            .unwrap()
            .list_entries()
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let tabs = if opts.include_tabs {
        state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .filter(|t| {
                !t.incognito
                    && (t.url.starts_with("http://") || t.url.starts_with("https://"))
            })
            .map(|t| SyncTab {
                title: t.title.clone(),
                url: t.url.clone(),
            })
            .collect()
    } else {
        Vec::new()
    };

    let local_id = load_peer_store().local_device_id;
    SyncBundle {
        version: 1,
        device_id: local_id,
        device_name: "MoonBrowser PC".to_string(),
        bookmarks,
        passwords,
        tabs,
    }
}

fn merge_incoming_bundle(
    state: &SharedState,
    incoming: SyncBundle,
    opts: SyncOptions,
) -> (usize, usize, usize) {
    let mut bm_added = 0usize;
    let mut pwd_added = 0usize;
    let mut tabs_added = 0usize;

    if opts.include_bookmarks && !incoming.bookmarks.is_empty() {
        let mut bms = state.bookmarks.lock().unwrap();
        for b in incoming.bookmarks {
            let url = b.url.trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://"))
                || is_blocked_navigation_scheme(&url)
            {
                continue;
            }
            if bms.iter().any(|x| x.url.eq_ignore_ascii_case(&url)) {
                continue;
            }
            bms.push(Bookmark {
                id: uuid::Uuid::new_v4().to_string(),
                title: if b.title.trim().is_empty() {
                    url.clone()
                } else {
                    b.title
                },
                url,
                folder: String::new(),
                created_at: if b.created_at > 0 {
                    b.created_at
                } else {
                    unix_now()
                },
            });
            bm_added += 1;
        }
    }

    if opts.include_passwords && !incoming.passwords.is_empty() {
        let mut vault = state.vault.lock().unwrap();
        if vault.is_unlocked() {
            if let Ok(n) = vault.merge_entries(incoming.passwords) {
                pwd_added = n;
            }
        }
    }

    if opts.include_tabs && !incoming.tabs.is_empty() {
        let mut tabs = state.tabs.lock().unwrap();
        for t in incoming.tabs {
            let url = t.url.trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://"))
                || is_blocked_navigation_scheme(&url)
            {
                continue;
            }
            if tabs
                .iter()
                .any(|x| !x.incognito && x.url.eq_ignore_ascii_case(&url))
            {
                continue;
            }
            // Add synced tabs as sleeping/lazy so zero extra WebView RAM is consumed until clicked
            let mut meta = TabMeta::new(url.clone(), false, true);
            meta.title = if t.title.trim().is_empty() {
                url
            } else {
                t.title
            };
            tabs.push(meta);
            tabs_added += 1;
        }
    }

    if bm_added > 0 || tabs_added > 0 {
        state.persist();
    }

    (bm_added, pwd_added, tabs_added)
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status_line: &str,
    body: &str,
) {
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status_line,
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn read_http_post_body(stream: &mut tokio::net::TcpStream) -> Result<(String, Vec<u8>), String> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = stream
            .read(&mut tmp)
            .await
            .map_err(|e| format!("Read error: {}", e))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > MAX_HTTP_BODY_BYTES + 8192 {
            return Err("Sync request exceeds 8 MiB limit.".to_string());
        }
        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let head_str = String::from_utf8_lossy(&buf[..pos]);
                for line in head_str.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_length = v.trim().parse::<usize>().unwrap_or(0);
                        }
                    }
                }
                if content_length > MAX_HTTP_BODY_BYTES {
                    return Err("Sync payload too large.".to_string());
                }
            }
        }
        if let Some(hend) = header_end {
            if buf.len() >= hend + content_length {
                let first_line = String::from_utf8_lossy(&buf[..hend])
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let body = buf[hend..hend + content_length].to_vec();
                return Ok((first_line, body));
            }
        }
    }
    Err("Incomplete HTTP request.".to_string())
}

/// Start an ephemeral, single-use local Wi-Fi E2E encrypted pairing server.
/// Automatically shuts down after 1 successful sync OR 3 minutes OR explicit stop().
pub async fn start_pairing_session(
    app: AppHandle,
    state: Arc<SharedState>,
    opts: SyncOptions,
    remember_peer: bool,
) -> Result<SyncSessionInfo, String> {
    start_session_internal(app, state, opts, remember_peer, None).await
}

pub async fn start_peer_resync_session(
    app: AppHandle,
    state: Arc<SharedState>,
    peer_id: String,
    opts: SyncOptions,
) -> Result<SyncSessionInfo, String> {
    let store = load_peer_store();
    let peer = store
        .peers
        .iter()
        .find(|p| p.device_id == peer_id)
        .ok_or_else(|| "Paired device not found.".to_string())?;
    let raw_key = B64URL
        .decode(peer.shared_key_b64.as_bytes())
        .map_err(|_| "Corrupted paired device key.".to_string())?;
    if raw_key.len() != 32 {
        return Err("Invalid paired device key length.".to_string());
    }
    let mut fixed_key = [0u8; 32];
    fixed_key.copy_from_slice(&raw_key);
    let info = start_session_internal(app.clone(), state.clone(), opts, true, Some((fixed_key, peer_id))).await?;
    fixed_key.zeroize();
    if store.lan_discovery_enabled && !state.local_sync.is_discovery_active() {
        let _ = start_lan_discovery(app, state).await;
    }
    Ok(info)
}

async fn start_session_internal(
    app: AppHandle,
    state: Arc<SharedState>,
    opts: SyncOptions,
    remember_peer: bool,
    preset_peer: Option<([u8; 32], String)>,
) -> Result<SyncSessionInfo, String> {
    if state.is_ghost_window {
        return Err("Local Wi-Fi Sync is disabled inside Ghost Windows.".to_string());
    }
    if opts.include_passwords && !state.vault.lock().unwrap().is_unlocked() {
        return Err("Unlock your local Password Vault first to include passwords in sync.".to_string());
    }

    // Stop any previous HTTP sync session cleanly (preserve active panel discovery if running)
    if let Some(mut handle) = state.local_sync.active.lock().unwrap().take() {
        if let Some(tx) = handle.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }

    let listener = TcpListener::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Failed to open local sync port: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Port error: {}", e))?
        .port();
    let lan_ip = detect_lan_ipv4();

    let mut key = [0u8; 32];
    let token_b64url = if let Some((preset_key, peer_token)) = preset_peer {
        key.copy_from_slice(&preset_key);
        peer_token
    } else {
        OsRng.fill_bytes(&mut key);
        let mut token_bytes = [0u8; 16];
        OsRng.fill_bytes(&mut token_bytes);
        B64URL.encode(token_bytes)
    };
    let key_b64url = B64URL.encode(key);
    let qr_uri = format!(
        "moonsync://v1?ip={}&port={}&key={}&token={}",
        lan_ip, port, key_b64url, token_b64url
    );
    let pairing_code = format!("{}:{}#{}#{}", lan_ip, port, key_b64url, token_b64url);
    let expires_at = unix_now() + SESSION_TIMEOUT_SECS as i64;

    let info = SyncSessionInfo {
        active: true,
        qr_uri,
        pairing_code,
        lan_ip,
        port,
        expires_at,
        include_bookmarks: opts.include_bookmarks,
        include_passwords: opts.include_passwords,
        include_tabs: opts.include_tabs,
    };

    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    *state.local_sync.active.lock().unwrap() = Some(ActiveSyncHandle {
        info: info.clone(),
        shutdown_tx: Some(shutdown_tx),
    });

    let app_srv = app.clone();
    let state_srv = state.clone();
    let expected_token = token_b64url.clone();

    tauri::async_runtime::spawn(async move {
        let deadline = tokio::time::sleep(std::time::Duration::from_secs(SESSION_TIMEOUT_SECS));
        tokio::pin!(deadline);

        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    break;
                }
                _ = &mut deadline => {
                    let _ = app_srv.emit("local-sync-event", SyncStatusEvent {
                        status: "stopped".to_string(),
                        message: "Pairing session timed out (3 min). Start a new session anytime.".to_string(),
                        bookmarks_added: 0,
                        passwords_added: 0,
                        tabs_added: 0,
                    });
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((mut stream, _peer)) = accepted else {
                        continue;
                    };
                    let Ok((first_line, body)) = read_http_post_body(&mut stream).await else {
                        write_http_response(&mut stream, "400 Bad Request", r#"{"error":"bad request"}"#).await;
                        continue;
                    };
                    if !first_line.starts_with("POST /sync ") {
                        write_http_response(&mut stream, "404 Not Found", r#"{"error":"not found"}"#).await;
                        continue;
                    }
                    let Ok(req_env) = serde_json::from_slice::<SyncRequestEnvelope>(&body) else {
                        write_http_response(&mut stream, "400 Bad Request", r#"{"error":"invalid json"}"#).await;
                        continue;
                    };
                    if !constant_time_eq(req_env.token.as_bytes(), expected_token.as_bytes()) {
                        write_http_response(&mut stream, "403 Forbidden", r#"{"error":"invalid pairing token"}"#).await;
                        continue;
                    }
                    let incoming = match decrypt_bundle(&req_env.nonce_b64, &req_env.ciphertext_b64, &key, REQ_AAD) {
                        Ok(b) => b,
                        Err(err) => {
                            write_http_response(&mut stream, "403 Forbidden", r#"{"error":"decryption failed"}"#).await;
                            let _ = app_srv.emit("local-sync-event", SyncStatusEvent {
                                status: "error".to_string(),
                                message: err,
                                bookmarks_added: 0,
                                passwords_added: 0,
                                tabs_added: 0,
                            });
                            continue;
                        }
                    };

                    let peer_dev_id = incoming.device_id.clone();
                    let peer_dev_name = incoming.device_name.clone();
                    // Build our outgoing bundle BEFORE merging peer's items so we send our clean snapshot,
                    // then merge incoming peer items into local state.
                    let local_bundle = build_local_bundle(&state_srv, opts);
                    let (bm_added, pwd_added, tabs_added) = merge_incoming_bundle(&state_srv, incoming, opts);
                    if remember_peer {
                        upsert_paired_peer(peer_dev_id, peer_dev_name, &key);
                        let _ = app_srv.emit("local-sync-peers", peers_snapshot(&state_srv));
                    }

                    match encrypt_bundle(&local_bundle, &key, RESP_AAD) {
                        Ok((nonce_b64, ciphertext_b64)) => {
                            let resp_json = serde_json::to_string(&SyncResponseEnvelope {
                                nonce_b64,
                                ciphertext_b64,
                            })
                            .unwrap_or_else(|_| "{}".to_string());
                            write_http_response(&mut stream, "200 OK", &resp_json).await;

                            let _ = app_srv.emit("tabs-changed", ());
                            let _ = app_srv.emit("local-sync-event", SyncStatusEvent {
                                status: "completed".to_string(),
                                message: format!(
                                    "Encrypted Wi-Fi sync complete (+{} bookmarks, +{} passwords, +{} tabs).",
                                    bm_added, pwd_added, tabs_added
                                ),
                                bookmarks_added: bm_added,
                                passwords_added: pwd_added,
                                tabs_added,
                            });
                            break; // Single-use pairing session closes automatically after sync!
                        }
                        Err(err) => {
                            write_http_response(&mut stream, "500 Internal Server Error", r#"{"error":"encrypt failed"}"#).await;
                            let _ = app_srv.emit("local-sync-event", SyncStatusEvent {
                                status: "error".to_string(),
                                message: err,
                                bookmarks_added: 0,
                                passwords_added: 0,
                                tabs_added: 0,
                            });
                            break;
                        }
                    }
                }
            }
        }

        key.zeroize();
        *state_srv.local_sync.active.lock().unwrap() = None;
    });

    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_e2e_aes_gcm_roundtrip_and_aad_rejection() {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        let bundle = SyncBundle {
            version: 1,
            device_id: "phone-1".to_string(),
            device_name: "MoonBrowser Phone".to_string(),
            bookmarks: vec![SyncBookmark {
                title: "Moon Test".to_string(),
                url: "https://example.com".to_string(),
                created_at: 1700000000,
            }],
            passwords: vec![],
            tabs: vec![SyncTab {
                title: "Example".to_string(),
                url: "https://example.com/page".to_string(),
            }],
        };

        let (nonce, ct) = encrypt_bundle(&bundle, &key, REQ_AAD).expect("encrypt");
        let dec = decrypt_bundle(&nonce, &ct, &key, REQ_AAD).expect("decrypt");
        assert_eq!(dec.bookmarks.len(), 1);
        assert_eq!(dec.bookmarks[0].url, "https://example.com");
        assert_eq!(dec.tabs.len(), 1);

        // Wrong AAD must be rejected by AES-GCM tag
        assert!(decrypt_bundle(&nonce, &ct, &key, RESP_AAD).is_err());

        // Wrong key must be rejected
        let mut wrong_key = key;
        wrong_key[0] ^= 0xFF;
        assert!(decrypt_bundle(&nonce, &ct, &wrong_key, REQ_AAD).is_err());
    }

    #[test]
    fn hmac_sha256_matches_rfc4231_test_vector() {
        // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = mac.iter().map(|b| format!("{:02x}", b)).collect();
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn paired_peer_beacon_hmac_verify_and_tamper_rejection() {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        let now = 1_760_000_000i64;
        let beacon = sign_beacon("peer-android-1", "MoonBrowser Android", 54321, now, &key);
        assert!(verify_beacon(&beacon, &key, now + 5));

        // Tampered sync_port must fail HMAC
        let mut tampered_port = beacon.clone();
        tampered_port.sync_port = 54322;
        assert!(!verify_beacon(&tampered_port, &key, now + 5));

        // Tampered device_name must fail HMAC
        let mut tampered_name = beacon.clone();
        tampered_name.device_name = "Spoofed Device".to_string();
        assert!(!verify_beacon(&tampered_name, &key, now + 5));

        // Wrong shared key must fail HMAC
        let mut wrong_key = key;
        wrong_key[3] ^= 0xAA;
        assert!(!verify_beacon(&beacon, &wrong_key, now + 5));

        // Expired timestamp (>120s skew) must fail
        assert!(!verify_beacon(&beacon, &key, now + 300));
    }
}
