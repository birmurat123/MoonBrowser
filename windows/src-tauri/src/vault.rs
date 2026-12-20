use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use rand::rngs::OsRng;
use rand::{Rng, RngCore};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

use crate::state::data_dir;

pub const KDF_MEMORY_KIB: u32 = 65536; // 64 MiB
pub const KDF_ITERATIONS: u32 = 3;
pub const KDF_PARALLELISM: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultEntry {
    pub id: String,
    pub origin: String,
    pub domain: String,
    pub username: String,
    pub password: String,
    pub notes: String,
    #[serde(default)]
    pub totp_secret: String,
    #[serde(default)]
    pub breached_count: Option<u64>,
    #[serde(default)]
    pub breach_checked_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Drop for VaultEntry {
    fn drop(&mut self) {
        self.password.zeroize();
        self.totp_secret.zeroize();
        self.notes.zeroize();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TotpCode {
    pub code: String,
    pub remaining_secs: u64,
    pub period: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VaultPayload {
    pub version: u32,
    pub entries: Vec<VaultEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KdfMetadata {
    pub algorithm: String,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
    pub salt_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultFileEnvelope {
    pub format: String,
    pub version: u32,
    pub kdf: KdfMetadata,
    pub cipher: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultStatus {
    pub initialized: bool,
    pub unlocked: bool,
    pub entry_count: usize,
    pub breached_entry_count: usize,
    pub windows_hello_available: bool,
    pub windows_hello_enabled: bool,
    pub passkeys_ready: bool,
    pub webauthn_api_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasswordGenOptions {
    #[serde(default = "default_gen_len")]
    pub length: usize,
    #[serde(default = "default_true")]
    pub uppercase: bool,
    #[serde(default = "default_true")]
    pub lowercase: bool,
    #[serde(default = "default_true")]
    pub digits: bool,
    #[serde(default = "default_true")]
    pub symbols: bool,
    #[serde(default)]
    pub mode: String, // "password" | "passphrase"
    #[serde(default = "default_word_count")]
    pub word_count: usize,
    #[serde(default = "default_separator")]
    pub separator: String,
    #[serde(default = "default_true")]
    pub include_number: bool,
}

fn default_gen_len() -> usize { 20 }
fn default_true() -> bool { true }
fn default_word_count() -> usize { 4 }
fn default_separator() -> String { "-".to_string() }

impl Default for PasswordGenOptions {
    fn default() -> Self {
        Self {
            length: 20,
            uppercase: true,
            lowercase: true,
            digits: true,
            symbols: true,
            mode: "password".to_string(),
            word_count: 4,
            separator: "-".to_string(),
            include_number: true,
        }
    }
}

pub struct VaultManager {
    vault_path: PathBuf,
    hello_key_path: PathBuf,
    master_key: Option<Zeroizing<[u8; 32]>>,
    salt: Option<[u8; 16]>,
    payload: VaultPayload,
}

impl Drop for VaultManager {
    fn drop(&mut self) {
        self.lock();
    }
}

impl VaultManager {
    pub fn new() -> Self {
        let dir = data_dir();
        Self::with_paths(dir.join("vault.moonvault"), dir.join("vault_hello.dpapi"))
    }

    pub fn with_paths(vault_path: PathBuf, hello_key_path: PathBuf) -> Self {
        Self {
            vault_path,
            hello_key_path,
            master_key: None,
            salt: None,
            payload: VaultPayload {
                version: 1,
                entries: Vec::new(),
            },
        }
    }

    pub fn is_initialized(&self) -> bool {
        self.vault_path.exists()
    }

    pub fn is_unlocked(&self) -> bool {
        self.master_key.is_some()
    }

    pub fn is_hello_enabled(&self) -> bool {
        self.hello_key_path.exists()
    }

    pub fn status(&self) -> VaultStatus {
        let (passkeys_ready, webauthn_api_version) = check_windows_webauthn_status();
        let breached_entry_count = if self.is_unlocked() {
            self.payload
                .entries
                .iter()
                .filter(|e| e.breached_count.unwrap_or(0) > 0)
                .count()
        } else {
            0
        };
        VaultStatus {
            initialized: self.is_initialized(),
            unlocked: self.is_unlocked(),
            entry_count: if self.is_unlocked() {
                self.payload.entries.len()
            } else {
                0
            },
            breached_entry_count,
            windows_hello_available: check_windows_hello_available(),
            windows_hello_enabled: self.is_hello_enabled(),
            passkeys_ready,
            webauthn_api_version,
        }
    }

    pub fn lock(&mut self) {
        if let Some(mut key) = self.master_key.take() {
            key.zeroize();
        }
        if let Some(mut salt) = self.salt.take() {
            salt.zeroize();
        }
        for e in &mut self.payload.entries {
            e.password.zeroize();
            e.totp_secret.zeroize();
            e.notes.zeroize();
        }
        self.payload.entries.clear();
    }

    pub fn create(&mut self, master_password: &str) -> Result<(), String> {
        if master_password.len() < 8 {
            return Err("Master password must be at least 8 characters.".to_string());
        }
        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);
        let key = derive_key_argon2id(
            master_password,
            &salt,
            KDF_MEMORY_KIB,
            KDF_ITERATIONS,
            KDF_PARALLELISM,
        )?;
        self.master_key = Some(key);
        self.salt = Some(salt);
        self.payload = VaultPayload {
            version: 1,
            entries: Vec::new(),
        };
        let _ = fs::remove_file(&self.hello_key_path);
        self.save_to_disk()
    }

    pub fn unlock(&mut self, master_password: &str) -> Result<(), String> {
        let env = read_envelope(&self.vault_path)?;
        let salt_bytes = B64
            .decode(&env.kdf.salt_b64)
            .map_err(|_| "Corrupted vault salt".to_string())?;
        if salt_bytes.len() != 16 {
            return Err("Invalid vault salt length".to_string());
        }
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&salt_bytes);

        let key = derive_key_argon2id(
            master_password,
            &salt,
            env.kdf.memory_kib,
            env.kdf.iterations,
            env.kdf.parallelism,
        )?;
        let payload = decrypt_envelope_with_key(&env, &key)?;
        self.master_key = Some(key);
        self.salt = Some(salt);
        self.payload = payload;
        Ok(())
    }

    pub fn enable_windows_hello(&self) -> Result<(), String> {
        let key = self
            .master_key
            .as_deref()
            .ok_or_else(|| "Unlock the vault first before enabling Windows Hello.".to_string())?;
        if !check_windows_hello_available() {
            return Err("Windows Hello is not available on this device.".to_string());
        }
        verify_windows_hello("Confirm Windows Hello to enable biometric vault unlock")?;
        let protected = dpapi_protect(key)?;
        fs::write(&self.hello_key_path, protected)
            .map_err(|e| format!("Failed to store Windows Hello key: {}", e))?;
        Ok(())
    }

    pub fn disable_windows_hello(&self) -> Result<(), String> {
        if self.hello_key_path.exists() {
            fs::remove_file(&self.hello_key_path)
                .map_err(|e| format!("Failed to remove Windows Hello key: {}", e))?;
        }
        Ok(())
    }

    pub fn unlock_with_windows_hello(&mut self) -> Result<(), String> {
        if !self.is_initialized() {
            return Err("Vault not initialized.".to_string());
        }
        if !self.hello_key_path.exists() {
            return Err("Windows Hello unlock is not enabled for this vault.".to_string());
        }
        verify_windows_hello("Unlock MoonBrowser Password Vault")?;
        let blob = fs::read(&self.hello_key_path)
            .map_err(|_| "Failed to read Windows Hello key blob.".to_string())?;
        let mut raw_key = dpapi_unprotect(&blob)?;
        if raw_key.len() != 32 {
            raw_key.zeroize();
            return Err("Invalid Windows Hello key length.".to_string());
        }
        let mut key = Zeroizing::new([0u8; 32]);
        key.copy_from_slice(&raw_key);
        raw_key.zeroize();

        let env = read_envelope(&self.vault_path)?;
        let salt_bytes = B64
            .decode(&env.kdf.salt_b64)
            .map_err(|_| "Corrupted vault salt".to_string())?;
        let mut salt = [0u8; 16];
        if salt_bytes.len() == 16 {
            salt.copy_from_slice(&salt_bytes);
        }
        let payload = decrypt_envelope_with_key(&env, &key)?;
        self.master_key = Some(key);
        self.salt = Some(salt);
        self.payload = payload;
        Ok(())
    }

    pub fn list_entries(&self) -> Result<Vec<VaultEntry>, String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        Ok(self.payload.entries.clone())
    }

    pub fn find_for_origin(&self, origin: &str) -> Vec<VaultEntry> {
        if !self.is_unlocked() {
            return Vec::new();
        }
        let target_domain = normalize_domain(origin);
        if target_domain.is_empty() {
            return Vec::new();
        }
        self.payload
            .entries
            .iter()
            .filter(|e| {
                e.origin.eq_ignore_ascii_case(origin)
                    || e.domain.eq_ignore_ascii_case(&target_domain)
                    || target_domain.ends_with(&format!(".{}", e.domain))
            })
            .cloned()
            .collect()
    }

    pub fn has_exact_credential(&self, origin: &str, username: &str, password: &str) -> bool {
        if !self.is_unlocked() {
            return false;
        }
        let dom = normalize_domain(origin);
        self.payload.entries.iter().any(|e| {
            (e.origin.eq_ignore_ascii_case(origin) || e.domain.eq_ignore_ascii_case(&dom))
                && e.username == username
                && e.password == password
        })
    }

    pub fn upsert_entry(
        &mut self,
        id: Option<String>,
        origin: String,
        username: String,
        password: String,
        notes: String,
        totp_secret: String,
    ) -> Result<VaultEntry, String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        let now = crate::state::unix_now();
        let domain = normalize_domain(&origin);
        let clean_totp = totp_secret.trim().to_string();

        // Update by explicit ID or matching domain+username
        if let Some(existing_id) = id {
            if let Some(entry) = self.payload.entries.iter_mut().find(|e| e.id == existing_id) {
                let pwd_changed = entry.password != password;
                entry.origin = origin;
                entry.domain = domain;
                entry.username = username;
                entry.password = password;
                entry.notes = notes;
                entry.totp_secret = clean_totp;
                if pwd_changed {
                    entry.breached_count = None;
                    entry.breach_checked_at = None;
                }
                entry.updated_at = now;
                let updated = entry.clone();
                self.save_to_disk()?;
                return Ok(updated);
            }
        } else if let Some(entry) = self
            .payload
            .entries
            .iter_mut()
            .find(|e| e.domain.eq_ignore_ascii_case(&domain) && e.username == username)
        {
            let pwd_changed = entry.password != password;
            entry.origin = origin;
            entry.password = password;
            if !notes.is_empty() {
                entry.notes = notes;
            }
            if !clean_totp.is_empty() {
                entry.totp_secret = clean_totp;
            }
            if pwd_changed {
                entry.breached_count = None;
                entry.breach_checked_at = None;
            }
            entry.updated_at = now;
            let updated = entry.clone();
            self.save_to_disk()?;
            return Ok(updated);
        }

        let entry = VaultEntry {
            id: Uuid::new_v4().to_string(),
            origin,
            domain,
            username,
            password,
            notes,
            totp_secret: clean_totp,
            breached_count: None,
            breach_checked_at: None,
            created_at: now,
            updated_at: now,
        };
        self.payload.entries.push(entry.clone());
        self.save_to_disk()?;
        Ok(entry)
    }

    /// Batch-merge imported passwords into the unlocked vault with newest-wins conflict resolution.
    /// Returns `(imported_or_updated_count, duplicates_skipped)`. Writes the encrypted vault once.
    pub fn merge_imported_passwords_batch(
        &mut self,
        rows: &mut Vec<crate::importer::ImportedPassword>,
    ) -> Result<(usize, usize), String> {
        if !self.is_unlocked() {
            for r in rows.iter_mut() {
                r.password.zeroize();
            }
            return Err("Unlock or create your local Password Vault first to import passwords.".to_string());
        }
        let now = crate::state::unix_now();
        let mut imported = 0usize;
        let mut skipped = 0usize;
        let mut dirty = false;

        for r in rows.iter_mut() {
            let domain = normalize_domain(&r.origin);
            let clean_totp = r.totp_secret.trim().to_string();
            let ts = if r.updated_at > 0 { r.updated_at } else { now };
            if let Some(existing) = self.payload.entries.iter_mut().find(|e| {
                (e.origin.eq_ignore_ascii_case(&r.origin) || (!domain.is_empty() && e.domain.eq_ignore_ascii_case(&domain)))
                    && e.username == r.username
            }) {
                if existing.password == r.password {
                    if existing.totp_secret.is_empty() && !clean_totp.is_empty() {
                        existing.totp_secret = clean_totp;
                        dirty = true;
                        imported += 1;
                    } else {
                        skipped += 1;
                    }
                } else if ts >= existing.updated_at {
                    // Newest password wins on conflict
                    existing.password = r.password.clone();
                    existing.origin = r.origin.clone();
                    existing.updated_at = ts;
                    if !r.notes.is_empty() && existing.notes.is_empty() {
                        existing.notes = r.notes.clone();
                    }
                    if !clean_totp.is_empty() {
                        existing.totp_secret = clean_totp;
                    }
                    existing.breached_count = None;
                    existing.breach_checked_at = None;
                    dirty = true;
                    imported += 1;
                } else {
                    skipped += 1;
                }
            } else {
                self.payload.entries.push(VaultEntry {
                    id: Uuid::new_v4().to_string(),
                    origin: r.origin.clone(),
                    domain,
                    username: r.username.clone(),
                    password: r.password.clone(),
                    notes: r.notes.clone(),
                    totp_secret: clean_totp,
                    breached_count: None,
                    breach_checked_at: None,
                    created_at: ts,
                    updated_at: ts,
                });
                dirty = true;
                imported += 1;
            }
            // Zeroize plaintext password buffer immediately after staging into vault
            r.password.zeroize();
            r.totp_secret.zeroize();
        }
        if dirty {
            self.save_to_disk()?;
        }
        Ok((imported, skipped))
    }

    pub fn set_entry_breach(&mut self, id: &str, count: u64) -> Result<(), String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        let now = crate::state::unix_now();
        let entry = self
            .payload
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| "Entry not found.".to_string())?;
        entry.breached_count = Some(count);
        entry.breach_checked_at = Some(now);
        self.save_to_disk()
    }

    pub fn delete_entry(&mut self, id: &str) -> Result<(), String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        let before = self.payload.entries.len();
        self.payload.entries.retain(|e| e.id != id);
        if self.payload.entries.len() == before {
            return Err("Entry not found.".to_string());
        }
        self.save_to_disk()
    }

    pub fn export_encrypted(&self, dest_path: &Path, export_password: &str) -> Result<(), String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        if export_password.len() < 8 {
            return Err("Export password must be at least 8 characters.".to_string());
        }
        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);
        let key = derive_key_argon2id(
            export_password,
            &salt,
            KDF_MEMORY_KIB,
            KDF_ITERATIONS,
            KDF_PARALLELISM,
        )?;
        let env = encrypt_payload_with_key(&self.payload, &key, &salt)?;
        drop(key);
        write_envelope(dest_path, &env)
    }

    pub fn import_encrypted(
        &mut self,
        src_path: &Path,
        import_password: &str,
    ) -> Result<usize, String> {
        if !self.is_unlocked() {
            return Err("Unlock your local vault before importing.".to_string());
        }
        let env = read_envelope(src_path)?;
        let salt = B64
            .decode(&env.kdf.salt_b64)
            .map_err(|_| "Invalid salt in import file.".to_string())?;
        let key = derive_key_argon2id(
            import_password,
            &salt,
            env.kdf.memory_kib,
            env.kdf.iterations,
            env.kdf.parallelism,
        )?;
        let imported = decrypt_envelope_with_key(&env, &key);
        drop(key);
        let imported = imported?;
        self.merge_entries(imported.entries)
    }

    pub fn merge_entries(&mut self, incoming: Vec<VaultEntry>) -> Result<usize, String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        let mut added_or_updated = 0usize;
        for mut item in incoming {
            if let Some(existing) = self.payload.entries.iter_mut().find(|e| {
                e.domain.eq_ignore_ascii_case(&item.domain) && e.username == item.username
            }) {
                if item.updated_at >= existing.updated_at
                    && (existing.password != item.password
                        || existing.totp_secret != item.totp_secret
                        || existing.notes != item.notes)
                {
                    existing.password.zeroize();
                    existing.password = std::mem::take(&mut item.password);
                    existing.notes.zeroize();
                    existing.notes = std::mem::take(&mut item.notes);
                    existing.origin = std::mem::take(&mut item.origin);
                    if !item.totp_secret.is_empty() {
                        existing.totp_secret.zeroize();
                        existing.totp_secret = std::mem::take(&mut item.totp_secret);
                    }
                    if item.breached_count.is_some() {
                        existing.breached_count = item.breached_count;
                        existing.breach_checked_at = item.breach_checked_at;
                    }
                    existing.updated_at = item.updated_at;
                    added_or_updated += 1;
                }
            } else {
                self.payload.entries.push(item);
                added_or_updated += 1;
            }
        }
        if added_or_updated > 0 {
            self.save_to_disk()?;
        }
        Ok(added_or_updated)
    }

    fn save_to_disk(&self) -> Result<(), String> {
        let key = self
            .master_key
            .as_deref()
            .ok_or_else(|| "Vault is locked.".to_string())?;
        let salt = self.salt.ok_or_else(|| "Vault salt missing.".to_string())?;
        let env = encrypt_payload_with_key(&self.payload, key, &salt)?;
        write_envelope(&self.vault_path, &env)
    }
}

const PASSPHRASE_WORDS: &[&str] = &[
    "amber", "anchor", "apollo", "arctic", "aspen", "atlas", "aurora", "autumn",
    "bamboo", "beacon", "birch", "breeze", "bronze", "canyon", "carbon", "cedar",
    "cipher", "cobalt", "comet", "copper", "coral", "cosmos", "crater", "crystal",
    "cypress", "delta", "desert", "drift", "eclipse", "ember", "emerald", "falcon",
    "fjord", "flint", "forest", "fossil", "galaxy", "garnet", "glacier", "granite",
    "harbor", "hazel", "helium", "horizon", "indigo", "island", "ivory", "jasper",
    "juniper", "kelvin", "kernel", "lagoon", "lantern", "laurel", "lotus", "lunar",
    "magnet", "maple", "marble", "meadow", "meteor", "mirage", "monsoon", "nebula",
    "nectar", "nickel", "nimbus", "nordic", "obsidian", "ocean", "olive", "onyx",
    "opal", "orbit", "orchid", "osprey", "otter", "oxygen", "pacific", "panther",
    "pebble", "phoenix", "pine", "planet", "plasma", "polaris", "prism", "pulsar",
    "quartz", "quasar", "raven", "redwood", "reef", "ridge", "river", "ruby",
    "saffron", "sage", "sapphire", "saturn", "sequoia", "shadow", "sierra", "silver",
    "slate", "solstice", "spruce", "starlight", "summit", "sunset", "timber", "titan",
    "topaz", "tundra", "umbra", "valley", "velvet", "verdict", "vertex", "voyage",
    "walnut", "willow", "winter", "xenon", "yarrow", "zenith", "zephyr", "zircon",
];

pub fn generate_password(opts: &PasswordGenOptions) -> String {
    if opts.mode.eq_ignore_ascii_case("passphrase") {
        let count = opts.word_count.clamp(3, 8);
        let sep = if opts.separator.is_empty() {
            "-"
        } else {
            opts.separator.as_str()
        };
        let mut rng = OsRng;
        let mut words: Vec<String> = Vec::with_capacity(count);
        for _ in 0..count {
            let w = PASSPHRASE_WORDS[rng.gen_range(0..PASSPHRASE_WORDS.len())];
            if opts.uppercase {
                let mut chs = w.chars();
                let cap = match chs.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chs.as_str()),
                    None => String::new(),
                };
                words.push(cap);
            } else {
                words.push(w.to_string());
            }
        }
        if opts.include_number {
            let idx = rng.gen_range(0..words.len());
            let num: u16 = rng.gen_range(10..100);
            words[idx].push_str(&num.to_string());
        }
        return words.join(sep);
    }

    let len = opts.length.clamp(8, 64);
    let mut pools: Vec<&[u8]> = Vec::new();
    if opts.uppercase {
        pools.push(b"ABCDEFGHJKLMNPQRSTUVWXYZ");
    }
    if opts.lowercase {
        pools.push(b"abcdefghijkmnopqrstuvwxyz");
    }
    if opts.digits {
        pools.push(b"23456789");
    }
    if opts.symbols {
        pools.push(b"!@#$%^&*-_=+?");
    }
    if pools.is_empty() {
        pools.push(b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789");
    }

    let combined: Vec<u8> = pools.iter().flat_map(|p| p.iter().copied()).collect();
    let mut rng = OsRng;
    let mut chars: Vec<u8> = Vec::with_capacity(len);
    for pool in &pools {
        if chars.len() < len {
            chars.push(pool[rng.gen_range(0..pool.len())]);
        }
    }
    while chars.len() < len {
        chars.push(combined[rng.gen_range(0..combined.len())]);
    }
    // Fisher-Yates shuffle with OsRng
    for i in (1..chars.len()).rev() {
        let j = rng.gen_range(0..=i);
        chars.swap(i, j);
    }
    String::from_utf8(chars).unwrap_or_default()
}

pub fn normalize_domain(origin_or_url: &str) -> String {
    if let Ok(u) = url::Url::parse(origin_or_url) {
        if let Some(h) = u.host_str() {
            return h.trim_start_matches("www.").to_lowercase();
        }
    }
    origin_or_url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_lowercase()
}

pub fn derive_key_argon2id(
    password: &str,
    salt: &[u8],
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
) -> Result<Zeroizing<[u8; 32]>, String> {
    let params = Params::new(memory_kib, iterations, parallelism, Some(32))
        .map_err(|e| format!("Invalid Argon2id parameters: {}", e))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(password.as_bytes(), salt, out.as_mut())
        .map_err(|e| format!("Key derivation failed: {}", e))?;
    Ok(out)
}

fn encrypt_payload_with_key(
    payload: &VaultPayload,
    key: &[u8; 32],
    salt: &[u8; 16],
) -> Result<VaultFileEnvelope, String> {
    let plaintext = Zeroizing::new(
        serde_json::to_vec(payload).map_err(|e| format!("Failed to serialize vault: {}", e))?,
    );
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Invalid cipher key".to_string())?;
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_slice())
        .map_err(|_| "Vault encryption failed".to_string())?;

    Ok(VaultFileEnvelope {
        format: "moonbrowser-vault".to_string(),
        version: 1,
        kdf: KdfMetadata {
            algorithm: "argon2id".to_string(),
            memory_kib: KDF_MEMORY_KIB,
            iterations: KDF_ITERATIONS,
            parallelism: KDF_PARALLELISM,
            salt_b64: B64.encode(salt),
        },
        cipher: "aes-256-gcm".to_string(),
        nonce_b64: B64.encode(nonce_bytes),
        ciphertext_b64: B64.encode(ciphertext),
    })
}

fn decrypt_envelope_with_key(
    env: &VaultFileEnvelope,
    key: &[u8; 32],
) -> Result<VaultPayload, String> {
    if env.format != "moonbrowser-vault" || env.version != 1 {
        return Err("Unsupported vault file format.".to_string());
    }
    let nonce_bytes = B64
        .decode(&env.nonce_b64)
        .map_err(|_| "Corrupted vault nonce".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("Invalid nonce length".to_string());
    }
    let ciphertext = B64
        .decode(&env.ciphertext_b64)
        .map_err(|_| "Corrupted vault ciphertext".to_string())?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Invalid cipher key".to_string())?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let mut plaintext = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| "Incorrect master password or corrupted vault.".to_string())?;
    let parsed = serde_json::from_slice::<VaultPayload>(&plaintext)
        .map_err(|_| "Vault contents corrupted.".to_string());
    plaintext.zeroize();
    parsed
}

fn read_envelope(path: &Path) -> Result<VaultFileEnvelope, String> {
    let raw = fs::read_to_string(path).map_err(|_| "Vault file not found.".to_string())?;
    serde_json::from_str::<VaultFileEnvelope>(&raw)
        .map_err(|_| "Invalid vault file JSON.".to_string())
}

fn write_envelope(path: &Path, env: &VaultFileEnvelope) -> Result<(), String> {
    let json = serde_json::to_string_pretty(env)
        .map_err(|e| format!("Failed to serialize envelope: {}", e))?;
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("moonvault.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Failed to write vault file: {}", e))?;
    fs::rename(&tmp, path).map_err(|e| format!("Failed to finalize vault file: {}", e))?;
    Ok(())
}

// --- Windows Hello + DPAPI implementation ---

#[cfg(target_os = "windows")]
fn check_windows_hello_available() -> bool {
    use windows::Security::Credentials::UI::{
        UserConsentVerifier, UserConsentVerifierAvailability,
    };
    let op = match UserConsentVerifier::CheckAvailabilityAsync() {
        Ok(o) => o,
        Err(_) => return false,
    };
    match op.join() {
        Ok(avail) => avail == UserConsentVerifierAvailability::Available,
        Err(_) => false,
    }
}

#[cfg(target_os = "windows")]
fn verify_windows_hello(message: &str) -> Result<(), String> {
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier};
    use windows_core::HSTRING;

    let msg = HSTRING::from(message);
    let op = UserConsentVerifier::RequestVerificationAsync(&msg)
        .map_err(|e| format!("Windows Hello request failed: {}", e))?;
    let res = op
        .join()
        .map_err(|e| format!("Windows Hello verification error: {}", e))?;
    if res == UserConsentVerificationResult::Verified {
        Ok(())
    } else {
        Err("Windows Hello verification was cancelled or failed.".to_string())
    }
}

#[cfg(target_os = "windows")]
fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            windows_core::PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("DPAPI protect failed: {}", e))?;
        let slice = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = slice.to_vec();
        slice.zeroize();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut core::ffi::c_void)));
        Ok(result)
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("DPAPI unprotect failed: {}", e))?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let result = slice.to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut core::ffi::c_void)));
        Ok(result)
    }
}

/// Query Windows native `webauthn.dll` (Windows Hello / FIDO2 / Passkeys) availability once and cache.
/// Zero overhead when idle and zero extra crate dependencies.
#[cfg(target_os = "windows")]
pub fn check_windows_webauthn_status() -> (bool, u32) {
    static CACHED: std::sync::OnceLock<(bool, u32)> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows_core::{s, w};

        unsafe {
            let Ok(hmod) = LoadLibraryW(w!("webauthn.dll")) else {
                return (false, 0);
            };
            let api_ver = match GetProcAddress(hmod, s!("WebAuthNGetApiVersionNumber")) {
                Some(p) => {
                    let func: unsafe extern "system" fn() -> u32 = std::mem::transmute(p);
                    func()
                }
                None => 0,
            };
            let uvpaa = match GetProcAddress(
                hmod,
                s!("WebAuthNIsUserVerifyingPlatformAuthenticatorAvailable"),
            ) {
                Some(p) => {
                    let func: unsafe extern "system" fn(*mut i32) -> i32 = std::mem::transmute(p);
                    let mut avail: i32 = 0;
                    func(&mut avail) == 0 && avail != 0
                }
                None => false,
            };
            // Passkeys passthrough is available whenever webauthn.dll API >= 1 (either via
            // Windows Hello platform authenticator or external FIDO2/hybrid security keys).
            (api_ver >= 1 || uvpaa, api_ver)
        }
    })
}

#[cfg(not(target_os = "windows"))]
fn check_windows_hello_available() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
fn verify_windows_hello(_message: &str) -> Result<(), String> {
    Err("Biometric unlock is not available on Linux; use your master passphrase.".to_string())
}

#[cfg(not(target_os = "windows"))]
fn dpapi_protect(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("Biometric key wrapping is not available on Linux.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn dpapi_unprotect(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("Biometric key unwrapping is not available on Linux.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn check_windows_webauthn_status() -> (bool, u32) {
    (false, 0)
}

/// Minimal self-contained SHA-1 (FIPS 180-4) raw 20-byte digest.
/// Used strictly for HIBP k-anonymity 5-char prefix lookup and RFC 6238 TOTP (HMAC-SHA1).
pub fn sha1_bytes(input: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

pub fn sha1_hex_upper(input: &[u8]) -> String {
    let b = sha1_bytes(input);
    let mut s = String::with_capacity(40);
    for byte in b {
        use std::fmt::Write;
        let _ = write!(&mut s, "{:02X}", byte);
    }
    s
}

/// RFC 2104 HMAC-SHA1 for RFC 6238 TOTP.
fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let kh = sha1_bytes(key);
        k_block[..20].copy_from_slice(&kh);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut i_pad = Vec::with_capacity(64 + data.len());
    for b in k_block {
        i_pad.push(b ^ 0x36);
    }
    i_pad.extend_from_slice(data);
    let inner = sha1_bytes(&i_pad);

    let mut o_pad = [0u8; 84];
    for i in 0..64 {
        o_pad[i] = k_block[i] ^ 0x5c;
    }
    o_pad[64..84].copy_from_slice(&inner);
    sha1_bytes(&o_pad)
}

/// RFC 4648 Base32 decoder (ignores whitespace, hyphens, and '=' padding).
fn decode_base32(raw: &str) -> Result<Vec<u8>, String> {
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    let mut out = Vec::new();
    for ch in raw.chars() {
        if ch.is_whitespace() || ch == '-' || ch == '=' {
            continue;
        }
        let val: u32 = match ch.to_ascii_uppercase() {
            'A'..='Z' => (ch.to_ascii_uppercase() as u32) - ('A' as u32),
            '2'..='7' => (ch as u32) - ('2' as u32) + 26,
            _ => return Err(format!("Invalid Base32 character '{}' in TOTP secret.", ch)),
        };
        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xFF) as u8);
        }
    }
    if out.is_empty() {
        return Err("Empty TOTP secret.".to_string());
    }
    Ok(out)
}

/// Parse either a raw Base32 secret OR a full `otpauth://totp/...` URI and generate an RFC 6238 TOTP code.
pub fn generate_totp(secret_or_uri: &str, unix_secs: u64) -> Result<TotpCode, String> {
    let trimmed = secret_or_uri.trim();
    if trimmed.is_empty() {
        return Err("No TOTP secret configured.".to_string());
    }
    let mut secret_b32 = trimmed.to_string();
    let mut digits: u32 = 6;
    let mut period: u64 = 30;

    if trimmed.to_ascii_lowercase().starts_with("otpauth://") {
        let u = url::Url::parse(trimmed).map_err(|_| "Invalid otpauth:// URI.".to_string())?;
        let mut found_secret = None;
        for (k, v) in u.query_pairs() {
            match k.to_ascii_lowercase().as_str() {
                "secret" => found_secret = Some(v.into_owned()),
                "digits" => {
                    if let Ok(d) = v.parse::<u32>() {
                        if d == 6 || d == 7 || d == 8 {
                            digits = d;
                        }
                    }
                }
                "period" => {
                    if let Ok(p) = v.parse::<u64>() {
                        if p >= 10 && p <= 300 {
                            period = p;
                        }
                    }
                }
                _ => {}
            }
        }
        secret_b32 = found_secret.ok_or_else(|| "Missing 'secret' parameter in otpauth:// URI.".to_string())?;
    }

    let key = decode_base32(&secret_b32)?;
    let counter = unix_secs / period;
    let remaining_secs = period - (unix_secs % period);
    let mac = hmac_sha1(&key, &counter.to_be_bytes());
    let offset = (mac[19] & 0x0f) as usize;
    let bin_code: u32 = (((mac[offset] & 0x7f) as u32) << 24)
        | ((mac[offset + 1] as u32) << 16)
        | ((mac[offset + 2] as u32) << 8)
        | (mac[offset + 3] as u32);
    let modulo = 10u32.pow(digits);
    let code = format!("{:0width$}", bin_code % modulo, width = digits as usize);
    Ok(TotpCode {
        code,
        remaining_secs,
        period,
    })
}

/// On-demand Have I Been Pwned k-anonymity check. Sends ONLY the first 5 SHA-1 hex chars
/// (with `Add-Padding: true`) and matches the remaining 35 chars locally.
pub async fn check_password_breach_hibp(password: &str) -> Result<u64, String> {
    let hash = sha1_hex_upper(password.as_bytes());
    let prefix = &hash[..5];
    let suffix = &hash[5..];
    let url = format!("https://api.pwnedpasswords.com/range/{}", prefix);

    let client = reqwest::Client::builder()
        .user_agent("MoonBrowser/1.1")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    let resp = client
        .get(&url)
        .header("Add-Padding", "true")
        .send()
        .await
        .map_err(|e| format!("HIBP request failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HIBP returned HTTP {}", resp.status()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("HIBP read error: {}", e))?;

    for line in body.lines() {
        if let Some((cand_suffix, count_str)) = line.trim().split_once(':') {
            if cand_suffix.eq_ignore_ascii_case(suffix) {
                let count = count_str.trim().parse::<u64>().unwrap_or(0);
                return Ok(count);
            }
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_standard_vector_for_hibp() {
        assert_eq!(
            sha1_hex_upper(b"password"),
            "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8"
        );
        assert_eq!(
            sha1_hex_upper(b"abc"),
            "A9993E364706816ABA3E25717850C26C9CD0D89D"
        );
    }

    #[test]
    fn vault_roundtrip_and_export_import() {
        let dir = std::env::temp_dir().join(format!("moonvault_test_{}", Uuid::new_v4()));
        let _ = fs::create_dir_all(&dir);
        let vp = dir.join("vault.moonvault");
        let hp = dir.join("hello.dpapi");
        let exp = dir.join("export.moonvault");

        let mut vm = VaultManager::with_paths(vp.clone(), hp.clone());
        vm.create("SuperSecretMaster123!").expect("create vault");
        assert!(vm.is_unlocked());

        vm.upsert_entry(
            None,
            "https://login.example.com".to_string(),
            "user@example.com".to_string(),
            "P@ssw0rd!".to_string(),
            "personal".to_string(),
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".to_string(),
        )
        .expect("upsert");

        let entry_id = vm.list_entries().unwrap()[0].id.clone();
        vm.set_entry_breach(&entry_id, 42).expect("set breach");
        assert_eq!(vm.status().breached_entry_count, 1);

        vm.export_encrypted(&exp, "TransferKey999!").expect("export");
        vm.lock();
        assert!(!vm.is_unlocked());
        assert!(vm.unlock("WrongPassword").is_err());

        vm.unlock("SuperSecretMaster123!").expect("unlock");
        let found = vm.find_for_origin("https://login.example.com");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].username, "user@example.com");
        assert_eq!(found[0].password, "P@ssw0rd!");
        assert_eq!(found[0].totp_secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(found[0].breached_count, Some(42));

        // Import into a fresh vault
        let vp2 = dir.join("vault2.moonvault");
        let mut vm2 = VaultManager::with_paths(vp2, dir.join("hello2.dpapi"));
        vm2.create("OtherMasterPass123!").expect("create2");
        let count = vm2
            .import_encrypted(&exp, "TransferKey999!")
            .expect("import");
        assert_eq!(count, 1);
        assert_eq!(vm2.list_entries().unwrap().len(), 1);

        let pw = generate_password(&PasswordGenOptions::default());
        assert_eq!(pw.len(), 20);

        let phrase = generate_password(&PasswordGenOptions {
            mode: "passphrase".to_string(),
            word_count: 4,
            separator: "-".to_string(),
            include_number: true,
            ..Default::default()
        });
        assert_eq!(phrase.split('-').count(), 4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn totp_matches_rfc6238_test_vectors() {
        // RFC 6238 Appendix B SHA-1 test secret ("12345678901234567890" in Base32)
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let t1 = generate_totp(secret, 59).expect("totp t=59");
        assert_eq!(t1.code, "287082");
        assert_eq!(t1.remaining_secs, 1);

        let uri = "otpauth://totp/Example:user@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8&period=30";
        let t2 = generate_totp(uri, 59).expect("totp uri 8-digit");
        assert_eq!(t2.code, "94287082");

        let t3 = generate_totp(secret, 1_111_111_109).expect("totp t=1111111109");
        assert_eq!(t3.code, "081804");
    }

    #[test]
    fn failed_unlock_keeps_vault_locked_and_clears_state_on_lock() {
        let dir = std::env::temp_dir().join(format!("moon_vault_zeroize_{}", Uuid::new_v4()));
        let _ = fs::create_dir_all(&dir);
        let mut vm = VaultManager::with_paths(dir.join("v.moonvault"), dir.join("h.bin"));
        vm.create("StrongMaster#2026").expect("create");
        vm.upsert_entry(
            None,
            "https://example.com".to_string(),
            "alice".to_string(),
            "TopSecret!99".to_string(),
            "recovery-pin-4411".to_string(),
            "GEZDGNBVGY3TQOJQ".to_string(),
        )
        .expect("upsert");
        assert!(vm.is_unlocked());
        assert!(vm.master_key.is_some());
        assert!(vm.salt.is_some());

        vm.lock();
        assert!(!vm.is_unlocked());
        assert!(vm.master_key.is_none());
        assert!(vm.salt.is_none());
        assert!(vm.payload.entries.is_empty());
        assert!(vm.list_entries().is_err());

        // Wrong password must fail and leave master_key / entries empty
        assert!(vm.unlock("WrongMaster#0000").is_err());
        assert!(!vm.is_unlocked());
        assert!(vm.master_key.is_none());
        assert!(vm.payload.entries.is_empty());

        // Correct password restores the entry cleanly
        vm.unlock("StrongMaster#2026").expect("re-unlock");
        let entries = vm.list_entries().expect("list");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].notes, "recovery-pin-4411");
        let _ = fs::remove_dir_all(&dir);
    }
}
