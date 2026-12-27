use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Returns true for URL schemes that must NEVER be navigated to from web content, omnibox, or IPC.
pub fn is_blocked_navigation_scheme(raw: &str) -> bool {
    // Drop ASCII controls and spaces so "java\\nscript:" and "\\tfile:" cannot slip past the prefix check.
    let lower: String = raw
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
        .flat_map(|c| c.to_lowercase())
        .collect();
    // OS protocol handlers that web content must never reach (code execution / NTLM leaks /
    // package installs): ms-msdt:, search-ms:, ms-officecmd:, shell:, smb:, apt: and friends.
    const OS_HANDLERS: [&str; 14] = [
        "ms-", "search-ms:", "search:", "shell:", "hcp:", "mk:", "its:", "jar:", "res:", "smb:", "nfs:", "apt:", "ghelp:", "help:",
    ];
    lower.starts_with("file:")
        || lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:text/html")
        || lower.starts_with("data:application/xhtml")
        || lower.starts_with("data:image/svg")
        || lower.starts_with("\\\\")
        || OS_HANDLERS.iter().any(|p| lower.starts_with(p))
}

fn default_true() -> bool {
    true
}

fn default_theme() -> String {
    "moon_purple".to_string()
}

fn default_accent() -> String {
    "#7c8cff".to_string()
}

fn default_doh() -> String {
    "off".to_string()
}

fn default_translate_lang() -> String {
    "en".to_string()
}

fn default_proxy_mode() -> String {
    "off".to_string()
}
fn default_proxy_scheme() -> String {
    "socks5".to_string()
}

fn default_ui_scale() -> u32 {
    100
}

fn default_ui_language() -> String {
    "en".to_string()
}

fn default_perf_mode() -> String {
    "custom".to_string()
}

fn default_ntp_dim() -> u32 {
    35
}

/// Built-in pages rendered by the browser UI itself (no web engine process).
pub const INTERNAL_PAGES: &[(&str, &str)] = &[
    ("moon://newtab", "New Tab"),
    ("moon://whatsnew", "What's New"),
    ("moon://gaming", "Gaming Hub"),
    ("moon://ai", "AI Hub"),
    ("moon://movies", "Movie Hub"),
    ("moon://settings", "Settings"),
    ("moon://bookmarks", "Bookmarks"),
];

pub fn internal_page_title(url: &str) -> Option<&'static str> {
    INTERNAL_PAGES
        .iter()
        .find(|(u, _)| url.eq_ignore_ascii_case(u))
        .map(|(_, t)| *t)
}

pub fn is_internal_page(url: &str) -> bool {
    internal_page_title(url).is_some()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabMeta {
    pub id: String,
    pub url: String,
    pub title: String,
    pub incognito: bool,
    pub sleeping: bool,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub blocked_count: u32,
    #[serde(default)]
    pub ads_blocked: u32,
    #[serde(default)]
    pub trackers_blocked: u32,
    #[serde(default)]
    pub fingerprinters_blocked: u32,
    #[serde(default)]
    pub cookie_banners_blocked: u32,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub playing_audio: bool,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    #[serde(default)]
    pub container_id: Option<String>,
    pub last_active_ts: i64,
}

impl TabMeta {
    pub fn new(url: String, incognito: bool, sleeping: bool) -> Self {
        let internal_title = internal_page_title(&url);
        Self {
            id: Uuid::new_v4().to_string(),
            title: if incognito && internal_title == Some("New Tab") {
                "Private Tab".to_string()
            } else {
                internal_title.unwrap_or("New Tab").to_string()
            },
            url,
            incognito,
            sleeping,
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            blocked_count: 0,
            ads_blocked: 0,
            trackers_blocked: 0,
            fingerprinters_blocked: 0,
            cookie_banners_blocked: 0,
            pinned: false,
            muted: false,
            playing_audio: false,
            group_id: None,
            workspace_id: default_workspace_id(),
            container_id: None,
            last_active_ts: unix_now(),
        }
    }

    pub fn reset_shield_counts(&mut self) {
        self.blocked_count = 0;
        self.ads_blocked = 0;
        self.trackers_blocked = 0;
        self.fingerprinters_blocked = 0;
        self.cookie_banners_blocked = 0;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default = "default_workspace_icon")]
    pub icon: String,
}

pub fn default_workspace_id() -> String {
    "general".to_string()
}

pub fn default_workspace_icon() -> String {
    "\u{1F310}".to_string()
}

pub fn default_workspaces() -> Vec<Workspace> {
    vec![Workspace {
        id: default_workspace_id(),
        name: "General".to_string(),
        color: "#7c8cff".to_string(),
        icon: default_workspace_icon(),
    }]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerDef {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub icon: String,
}

pub fn default_containers() -> Vec<ContainerDef> {
    vec![
        ContainerDef {
            id: "personal".to_string(),
            name: "Personal".to_string(),
            color: "#3b82f6".to_string(),
            icon: "\u{1F464}".to_string(),
        },
        ContainerDef {
            id: "work".to_string(),
            name: "Work".to_string(),
            color: "#a855f7".to_string(),
            icon: "\u{1F4BC}".to_string(),
        },
        ContainerDef {
            id: "shopping".to_string(),
            name: "Shopping".to_string(),
            color: "#10b981".to_string(),
            icon: "\u{1F6D2}".to_string(),
        },
        ContainerDef {
            id: "banking".to_string(),
            name: "Banking".to_string(),
            color: "#f59e0b".to_string(),
            icon: "\u{1F3E6}".to_string(),
        },
    ]
}

pub fn sanitize_container_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.len() > 32 || trimmed.contains("..") {
        return None;
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return None;
    }
    Some(trimmed)
}

/// Resolves the isolated storage directory for a container without creating it eagerly.
pub fn container_data_dir(container_id: &str) -> Option<PathBuf> {
    let safe = sanitize_container_id(container_id)?;
    Some(data_dir().join("containers").join(safe))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub group_id: Option<String>,
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    #[serde(default)]
    pub container_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedDialItem {
    pub id: String,
    pub title: String,
    pub url: String,
}

pub fn default_speed_dial() -> Vec<SpeedDialItem> {
    vec![
        SpeedDialItem {
            id: "sd-google".to_string(),
            title: "Google".to_string(),
            url: "https://www.google.com".to_string(),
        },
        SpeedDialItem {
            id: "sd-youtube".to_string(),
            title: "YouTube".to_string(),
            url: "https://www.youtube.com".to_string(),
        },
        SpeedDialItem {
            id: "sd-wiki".to_string(),
            title: "Wikipedia".to_string(),
            url: "https://en.wikipedia.org".to_string(),
        },
        SpeedDialItem {
            id: "sd-github".to_string(),
            title: "GitHub".to_string(),
            url: "https://github.com".to_string(),
        },
        SpeedDialItem {
            id: "sd-reddit".to_string(),
            title: "Reddit".to_string(),
            url: "https://www.reddit.com".to_string(),
        },
        SpeedDialItem {
            id: "sd-hn".to_string(),
            title: "Hacker News".to_string(),
            url: "https://news.ycombinator.com".to_string(),
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutofillEntry {
    pub id: String,
    pub kind: String, // "field" | "address"
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedSearchEngine {
    pub name: String,
    pub keyword: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    pub visited_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: String,
    pub filename: String,
    pub path: String,
    pub url: String,
    pub bytes_received: i64,
    pub total_bytes: i64,
    pub state: String, // "in_progress" | "paused" | "completed" | "interrupted"
    #[serde(default)]
    pub can_resume: bool,
    #[serde(default)]
    pub paused: bool,
    pub started_at: i64,
    /// Saved to a location the user picked in a Save dialog
    #[serde(default)]
    pub user_chosen: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserSettings {
    pub search_engine: String, // "google" | "duckduckgo" | "bing" | "startpage" | "custom"
    pub custom_search_url: String,
    pub homepage: String,
    pub https_only: bool,
    pub adblock_enabled: bool,
    #[serde(default = "default_true")]
    pub annoyances_enabled: bool,
    #[serde(default = "default_true")]
    pub easyprivacy_enabled: bool,
    #[serde(default = "default_true")]
    pub privacy_lists_enabled: bool,
    #[serde(default = "default_true")]
    pub cookie_banners_enabled: bool,
    #[serde(default = "default_true")]
    pub fingerprinting_protection: bool,
    #[serde(default = "default_true")]
    pub strip_tracking_params: bool,
    #[serde(default = "default_true")]
    pub block_third_party_cookies: bool,
    #[serde(default = "default_true")]
    pub redirect_amp: bool,
    #[serde(default = "default_true")]
    pub block_autoplay_sound: bool,
    #[serde(default = "default_doh")]
    pub doh_provider: String, // "off" | "cloudflare" | "quad9" | "mullvad" | "adguard" | "custom"
    #[serde(default)]
    pub custom_dns_url: String,
    pub sleep_timeout_minutes: u32, // 0 = disabled, default 5
    pub show_bookmarks_bar: bool,
    pub restore_tabs_on_startup: bool,
    #[serde(default = "default_theme")]
    pub theme_preset: String, // "moon_purple" | "eclipse_red" | "nebula_teal" | "custom"
    #[serde(default = "default_accent")]
    pub accent_color: String,
    #[serde(default)]
    pub ui_sounds_enabled: bool,
    #[serde(default)]
    pub ram_limit_mb: u32, // 0 = off; sleeps background tabs only
    #[serde(default)]
    pub vertical_tabs: bool,
    #[serde(default)]
    pub tab_hover_previews: bool,
    #[serde(default)]
    pub hover_converter_enabled: bool,
    #[serde(default = "default_translate_lang")]
    pub translate_target_lang: String,
    #[serde(default = "default_proxy_mode")]
    pub proxy_mode: String, // "off" | "local_socks" | "custom_proxy" (legacy: "http" | "socks5")
    #[serde(default = "default_proxy_scheme")]
    pub proxy_scheme: String, // "socks5" | "http" | "https"
    #[serde(default)]
    pub proxy_host: String,
    #[serde(default)]
    pub proxy_port: u16,
    #[serde(default)]
    pub proxy_bypass_list: String,
    #[serde(default = "default_true")]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub default_browser_prompt_dismissed: bool,
    /// Version the user chose "Skip this version" for (strict semver string, or empty).
    #[serde(default)]
    pub skipped_update_version: String,
    #[serde(default)]
    pub high_contrast: bool,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: u32,
    #[serde(default)]
    pub v11_migrated: bool,
    /// v1.1.24: memory budget on by default (1 GB) for installs that never chose one
    #[serde(default)]
    pub memory_budget_migrated: bool,
    /// UI language: one of `crate::i18n::UI_LANGS` (anything else is treated as "en")
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
    /// Download folder; empty = system Downloads folder
    #[serde(default)]
    pub download_dir: String,
    /// Ask where to save each download
    #[serde(default)]
    pub ask_download_location: bool,
    /// Switch to tabs opened from links / window.open (false = open in background)
    #[serde(default = "default_true")]
    pub switch_to_new_tabs: bool,
    /// Middle-click on a link or bookmark opens a background tab and stays on the current page
    #[serde(default = "default_true")]
    pub middle_click_open_in_background: bool,
    /// "lite" (recommended low-resource preset) | "custom"
    #[serde(default = "default_perf_mode")]
    pub perf_mode: String,
    /// Optional mods the user turned on: "gaming", "ai"
    #[serde(default)]
    pub enabled_mods: Vec<String>,
    #[serde(default = "default_true")]
    pub ntp_show_clock: bool,
    #[serde(default = "default_true")]
    pub ntp_show_date: bool,
    #[serde(default = "default_true")]
    pub ntp_show_search: bool,
    #[serde(default = "default_true")]
    pub ntp_show_speed_dial: bool,
    #[serde(default)]
    pub ntp_show_greeting: bool,
    #[serde(default)]
    pub ntp_greeting_name: String,
    /// true when a custom background image is stored (image itself lives in a separate file)
    #[serde(default)]
    pub ntp_bg_enabled: bool,
    #[serde(default = "default_ntp_dim")]
    pub ntp_bg_dim: u32,
    /// Audio output device name ("" = system default)
    #[serde(default)]
    pub audio_output_device: String,
    /// Allow the online translation fallback (sends page URL/text to the translation service)
    #[serde(default)]
    pub translate_online_enabled: bool,
    /// Installed browser extensions are active (Windows only)
    #[serde(default = "default_true")]
    pub extensions_enabled: bool,
    /// Last app version whose "What's New" page was shown
    #[serde(default)]
    pub last_seen_version: String,
    /// Block popunder / deceptive popup windows
    #[serde(default = "default_true")]
    pub block_popunders: bool,
    /// Moon SafeGuard phishing & malware navigation shield
    #[serde(default = "default_true")]
    pub safeguard_enabled: bool,
    /// Opt-in Microsoft SmartScreen reputation checks for browsing tabs (OFF by default:
    /// SmartScreen sends visited URLs to Microsoft; Moon SafeGuard protects locally instead).
    /// Read it through `smartscreen_active`, which keeps Ghost Windows excluded.
    #[serde(default)]
    pub smartscreen_enabled: bool,
    /// Built-in YouTube ad & annoyance blocker script
    #[serde(default = "default_true")]
    pub youtube_adblock_enabled: bool,
    /// Floating Picture-in-Picture button on HTML5 videos
    #[serde(default = "default_true")]
    pub video_pip_enabled: bool,
    /// Built-in Password Vault autofill helper on pages
    #[serde(default = "default_true")]
    pub password_autofill_enabled: bool,
    /// Show speaker/mute indicator buttons on tabs playing audio
    #[serde(default = "default_true")]
    pub show_tab_audio_indicators: bool,
    /// Compact tab strip density
    #[serde(default)]
    pub compact_tabs: bool,
    /// Smooth UI transitions and animations
    #[serde(default = "default_true")]
    pub smooth_animations: bool,
    /// Show Split Screen button in the toolbar
    #[serde(default = "default_true")]
    pub show_toolbar_split_btn: bool,
    /// Show Quick Search / Command Palette button in the toolbar
    #[serde(default = "default_true")]
    pub show_toolbar_cmd_btn: bool,
    /// Show Moon Control (RAM/CPU) button in the toolbar
    #[serde(default = "default_true")]
    pub show_toolbar_control_btn: bool,
    /// Show Copy Clean Link button inside the address bar
    #[serde(default = "default_true")]
    pub show_toolbar_copy_clean_btn: bool,
    /// Show blocked counter badge next to the Shield icon
    #[serde(default = "default_true")]
    pub show_shield_badge_count: bool,
    /// Active curated user profile summary ("minimal", single id, or "multi")
    #[serde(default = "default_profile")]
    pub active_profile: String,
    /// Stackable multi-select active profiles (empty = Minimal zero-overhead baseline)
    #[serde(default)]
    pub active_profiles: Vec<String>,
    /// User-created custom profiles with built-in features & extension bundles
    #[serde(default)]
    pub custom_profiles: Vec<CustomProfile>,
    /// Opt-in Movie Hub locked page (moon://movies); strictly off by default
    #[serde(default)]
    pub mod_movie_hub: bool,
    /// Cinema Lights-Off dimmer for video sites (zero overhead when off)
    #[serde(default)]
    pub cinema_dimmer_enabled: bool,
    /// Per-tab Web Audio boost 100%-200% (zero overhead when off)
    #[serde(default)]
    pub audio_boost_enabled: bool,
    /// Game Audio Focus: auto-mute background tabs when switching or playing foreground audio
    #[serde(default)]
    pub focus_mute_background_enabled: bool,
    /// Dark Reader Mode address-bar toggle (zero overhead when off)
    #[serde(default)]
    pub reader_mode_enabled: bool,
    /// Dark collapsible JSON formatter for raw JSON pages (zero overhead when off)
    #[serde(default)]
    pub json_formatter_enabled: bool,
    /// Quick Copy Page as Markdown action (zero overhead when off)
    #[serde(default)]
    pub quick_copy_markdown_enabled: bool,
    /// Reader Mode persisted typography preferences (zero overhead when inactive)
    #[serde(default = "default_reader_font_size")]
    pub reader_font_size: u32,
    #[serde(default = "default_reader_width")]
    pub reader_width: String,
    #[serde(default = "default_reader_font")]
    pub reader_font: String,
    #[serde(default = "default_reader_theme")]
    pub reader_theme: String,
    #[serde(default = "default_reader_spacing")]
    pub reader_spacing: String,
    /// Custom HTTPS filter list URLs added by the user (zero overhead when empty)
    #[serde(default)]
    pub custom_filter_lists: Vec<String>,
}

fn default_reader_font_size() -> u32 { 18 }
fn default_reader_width() -> String { "medium".to_string() }
fn default_reader_font() -> String { "serif".to_string() }
fn default_reader_theme() -> String { "night".to_string() }
fn default_reader_spacing() -> String { "normal".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomProfile {
    pub id: String,
    pub name: String,
    #[serde(default = "default_custom_icon")]
    pub icon: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub ram_limit_mb: Option<u32>,
    #[serde(default)]
    pub extension_ids: Vec<String>,
}

fn default_custom_icon() -> String {
    "✨".to_string()
}

fn default_profile() -> String {
    "minimal".to_string()
}

impl BrowserSettings {
    /// Whether SmartScreen may run in this window. Ghost Windows never use it, whatever the
    /// setting says, because it would send the visited URLs to Microsoft.
    pub fn smartscreen_active(&self, is_ghost_window: bool) -> bool {
        self.smartscreen_enabled && !is_ghost_window
    }
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            search_engine: "google".to_string(),
            custom_search_url: "https://www.google.com/search?q=%s".to_string(),
            homepage: "moon://newtab".to_string(),
            https_only: true,
            adblock_enabled: true,
            annoyances_enabled: true,
            easyprivacy_enabled: true,
            privacy_lists_enabled: true,
            cookie_banners_enabled: true,
            fingerprinting_protection: true,
            strip_tracking_params: true,
            block_third_party_cookies: true,
            redirect_amp: true,
            block_autoplay_sound: true,
            doh_provider: "off".to_string(),
            custom_dns_url: String::new(),
            sleep_timeout_minutes: 5,
            show_bookmarks_bar: true,
            restore_tabs_on_startup: true,
            theme_preset: "moon_purple".to_string(),
            accent_color: "#7c8cff".to_string(),
            ui_sounds_enabled: false,
            ram_limit_mb: 1024,
            vertical_tabs: false,
            tab_hover_previews: false,
            hover_converter_enabled: false,
            translate_target_lang: "en".to_string(),
            proxy_mode: "off".to_string(),
            proxy_scheme: "socks5".to_string(),
            proxy_host: String::new(),
            proxy_port: 0,
            proxy_bypass_list: String::new(),
            onboarding_completed: false,
            default_browser_prompt_dismissed: false,
            skipped_update_version: String::new(),
            high_contrast: false,
            ui_scale: 100,
            v11_migrated: true,
            memory_budget_migrated: true,
            ui_language: "en".to_string(),
            download_dir: String::new(),
            ask_download_location: false,
            switch_to_new_tabs: true,
            middle_click_open_in_background: true,
            perf_mode: "custom".to_string(),
            enabled_mods: Vec::new(),
            ntp_show_clock: true,
            ntp_show_date: true,
            ntp_show_search: true,
            ntp_show_speed_dial: true,
            ntp_show_greeting: false,
            ntp_greeting_name: String::new(),
            ntp_bg_enabled: false,
            ntp_bg_dim: 35,
            audio_output_device: String::new(),
            translate_online_enabled: false,
            extensions_enabled: true,
            last_seen_version: String::new(),
            block_popunders: true,
            safeguard_enabled: true,
            smartscreen_enabled: false,
            youtube_adblock_enabled: true,
            video_pip_enabled: true,
            password_autofill_enabled: true,
            show_tab_audio_indicators: true,
            compact_tabs: false,
            smooth_animations: true,
            show_toolbar_split_btn: true,
            show_toolbar_cmd_btn: true,
            show_toolbar_control_btn: true,
            show_toolbar_copy_clean_btn: true,
            show_shield_badge_count: true,
            active_profile: "minimal".to_string(),
            active_profiles: Vec::new(),
            custom_profiles: Vec::new(),
            mod_movie_hub: false,
            cinema_dimmer_enabled: false,
            audio_boost_enabled: false,
            focus_mute_background_enabled: false,
            reader_mode_enabled: false,
            json_formatter_enabled: false,
            quick_copy_markdown_enabled: false,
            reader_font_size: 18,
            reader_width: "medium".to_string(),
            reader_font: "serif".to_string(),
            reader_theme: "night".to_string(),
            reader_spacing: "normal".to_string(),
            custom_filter_lists: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    #[serde(default)]
    pub container_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedState {
    pub settings: BrowserSettings,
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub adblock_disabled_domains: HashSet<String>,
    pub saved_tabs: Vec<SavedTab>,
    pub active_tab_index: usize,
    #[serde(default)]
    pub force_dark_domains: HashSet<String>,
    #[serde(default)]
    pub webrtc_allowed_domains: HashSet<String>,
    #[serde(default)]
    pub site_zoom: HashMap<String, f64>,
    #[serde(default)]
    pub tab_groups: Vec<TabGroup>,
    #[serde(default = "default_speed_dial")]
    pub speed_dial: Vec<SpeedDialItem>,
    #[serde(default)]
    pub autofill_entries: Vec<AutofillEntry>,
    #[serde(default)]
    pub search_engines: Vec<ImportedSearchEngine>,
    /// Per-host custom cosmetic selectors from Element Picker (host -> CSS selectors)
    #[serde(default)]
    pub custom_cosmetic_rules: HashMap<String, Vec<String>>,
    #[serde(default = "default_workspaces")]
    pub workspaces: Vec<Workspace>,
    #[serde(default = "default_workspace_id")]
    pub active_workspace_id: String,
    #[serde(default = "default_containers")]
    pub containers: Vec<ContainerDef>,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            settings: BrowserSettings::default(),
            bookmarks: Vec::new(),
            history: Vec::new(),
            adblock_disabled_domains: HashSet::new(),
            saved_tabs: Vec::new(),
            active_tab_index: 0,
            force_dark_domains: HashSet::new(),
            webrtc_allowed_domains: HashSet::new(),
            site_zoom: HashMap::new(),
            tab_groups: Vec::new(),
            speed_dial: default_speed_dial(),
            autofill_entries: Vec::new(),
            search_engines: Vec::new(),
            custom_cosmetic_rules: HashMap::new(),
            workspaces: default_workspaces(),
            active_workspace_id: default_workspace_id(),
            containers: default_containers(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutInsets {
    #[serde(default)]
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub overlay_open: bool,
}

impl Default for LayoutInsets {
    fn default() -> Self {
        Self {
            left: 0.0,
            top: 75.0,
            right: 0.0,
            overlay_open: false,
        }
    }
}

pub fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("MOON_DATA_DIR") {
        let dir = PathBuf::from(custom);
        let _ = fs::create_dir_all(&dir);
        return dir;
    }
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("MoonBrowser");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Isolated engine folder for a detached (satellite) window. A unique folder gives that
/// window its own engine process group, so streaming apps that capture only the detached
/// window can hear page sound. Ghost Windows keep their own Tor profile and never use this.
pub fn satellite_engine_dir(token: &str) -> Option<PathBuf> {
    let safe = sanitize_container_id(token)?;
    Some(data_dir().join("satellite-engines").join(safe))
}

/// Cookie handoff files live only under the MoonBrowser data directory.
pub fn satellite_handoff_dir() -> PathBuf {
    let dir = data_dir().join("satellite-handoff");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Remove leftover atomic-save temp files, stale cookie handoff files, dead satellite
/// engine folders, and stale Ghost Window session folders. Safe at startup: no save is
/// in flight yet. Live satellite and Ghost Window folders are left alone.
pub fn cleanup_stale_temp_files() -> usize {
    let mut removed = 0usize;
    let root = data_dir();
    removed += remove_tmp_files(&root);
    removed += remove_tmp_files(&root.join("lists"));
    let handoff = root.join("satellite-handoff");
    if let Ok(entries) = fs::read_dir(&handoff) {
        let cutoff = SystemTime::now()
            .checked_sub(std::time::Duration::from_secs(120))
            .unwrap_or(UNIX_EPOCH);
        for entry in entries.flatten() {
            let path = entry.path();
            let stale = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .map(|t| t < cutoff)
                .unwrap_or(false);
            if stale && path.extension().and_then(|e| e.to_str()) == Some("json") && fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    let engines = root.join("satellite-engines");
    if let Ok(entries) = fs::read_dir(&engines) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(pid) = name.strip_prefix('s').and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            if !pid_is_alive(pid) && fs::remove_dir_all(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed += crate::tor_mgr::sweep_stale_ghost_session_dirs();
    removed
}

fn remove_tmp_files(dir: &std::path::Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("tmp") && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

pub(crate) fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        unix_pid_is_alive(pid)
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(handle) => {
                    let _ = CloseHandle(handle);
                    true
                }
                Err(_) => false,
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        true
    }
}

#[cfg(unix)]
fn unix_pid_is_alive(pid: u32) -> bool {
    if pid > i32::MAX as u32 {
        return false;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let rc = unsafe { kill(pid as i32, 0) };
    if rc == 0 {
        return true;
    }
    // EPERM means the process exists but this user cannot signal it.
    std::io::Error::last_os_error().raw_os_error() == Some(1)
}

pub fn is_safe_satellite_handoff_path(path: &str) -> Option<PathBuf> {
    let t = path.trim();
    if t.is_empty() || t.contains('\0') || t.starts_with("\\\\") {
        return None;
    }
    let p = PathBuf::from(t);
    if p.extension().and_then(|e| e.to_str()) != Some("json") {
        return None;
    }
    let base = satellite_handoff_dir();
    let canon_base = fs::canonicalize(&base).unwrap_or(base);
    let canon = fs::canonicalize(&p).ok()?;
    canon.starts_with(&canon_base).then_some(canon)
}

pub fn state_file_path() -> PathBuf {
    data_dir().join("state.json")
}

pub fn load_persisted_state() -> PersistedState {
    let path = state_file_path();
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(mut state) = serde_json::from_str::<PersistedState>(&raw) {
            if !state.settings.v11_migrated {
                // Upgrade v1.0 installs so full tracker protection is ON by default in v1.1
                state.settings.easyprivacy_enabled = true;
                state.settings.privacy_lists_enabled = true;
                state.settings.cookie_banners_enabled = true;
                state.settings.fingerprinting_protection = true;
                state.settings.strip_tracking_params = true;
                state.settings.block_third_party_cookies = true;
                state.settings.redirect_amp = true;
                state.settings.block_autoplay_sound = true;
                state.settings.v11_migrated = true;
            }
            if !state.settings.memory_budget_migrated {
                if state.settings.ram_limit_mb == 0 {
                    state.settings.ram_limit_mb = 1024;
                }
                state.settings.memory_budget_migrated = true;
            }
            if state.settings.theme_preset == "gx_red" {
                state.settings.theme_preset = "eclipse_red".to_string();
            } else if state.settings.theme_preset == "cyber_teal" {
                state.settings.theme_preset = "nebula_teal".to_string();
            }
            if state.speed_dial.is_empty() {
                state.speed_dial = default_speed_dial();
            }
            if !state.workspaces.iter().any(|w| w.id == "general") {
                state.workspaces.insert(0, default_workspaces().remove(0));
            }
            if !state.workspaces.iter().any(|w| w.id == state.active_workspace_id) {
                state.active_workspace_id = default_workspace_id();
            }
            if state.containers.is_empty() {
                state.containers = default_containers();
            }
            return state;
        }
    }
    PersistedState::default()
}

/// Write `bytes` to a sibling temp file, flush it to disk, then rename over `path`.
/// A crash mid-write leaves the previous file intact.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp_os = path.as_os_str().to_os_string();
    tmp_os.push(".tmp");
    let tmp = PathBuf::from(tmp_os);
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

pub fn save_persisted_state(state: &PersistedState) {
    let path = state_file_path();
    if let Ok(json) = serde_json::to_string(state) {
        let _ = write_atomic(&path, json.as_bytes());
    }
}

pub fn resolve_input_to_url(input: &str, settings: &BrowserSettings) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return settings.homepage.clone();
    }
    if is_blocked_navigation_scheme(trimmed) {
        return "moon://newtab".to_string();
    }
    if trimmed.eq_ignore_ascii_case("moon://newtab") || trimmed.eq_ignore_ascii_case("about:newtab") {
        return "moon://newtab".to_string();
    }
    if let Some((u, _)) = INTERNAL_PAGES.iter().find(|(u, _)| trimmed.eq_ignore_ascii_case(u)) {
        return (*u).to_string();
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return trimmed.to_string();
    }
    if trimmed.starts_with("about:") {
        return trimmed.to_string();
    }
    // Pages of installed extensions (options / popup pages)
    if trimmed.starts_with("chrome-extension://") && !trimmed.contains(' ') {
        return trimmed.to_string();
    }
    let has_space = trimmed.contains(' ');
    let looks_like_host = !has_space
        && (trimmed.starts_with("localhost")
            || trimmed.starts_with("127.0.0.1")
            || trimmed.starts_with("[::1]")
            || (trimmed.contains('.') && !trimmed.starts_with('.') && !trimmed.ends_with('.')));

    if looks_like_host {
        if trimmed.starts_with("localhost")
            || trimmed.starts_with("127.0.0.1")
            || trimmed.starts_with("[::1]")
        {
            return format!("http://{}", trimmed);
        }
        return format!("https://{}", trimmed);
    }

    let encoded = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect::<String>();
    match settings.search_engine.as_str() {
        "duckduckgo" => format!("https://duckduckgo.com/?q={}", encoded),
        "bing" => format!("https://www.bing.com/search?q={}", encoded),
        "startpage" => format!("https://www.startpage.com/do/search?q={}", encoded),
        "custom" => {
            if settings.custom_search_url.contains("%s") {
                settings.custom_search_url.replace("%s", &encoded)
            } else {
                format!("https://www.google.com/search?q={}", encoded)
            }
        }
        _ => format!("https://www.google.com/search?q={}", encoded),
    }
}

pub fn extract_host(url_str: &str) -> Option<String> {
    if let Some(host) = extract_http_host_fast(url_str) {
        return Some(host);
    }
    url::Url::parse(url_str)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
}

/// Fast host parse for ordinary http(s) URLs. Returns None when the URL needs the full parser.
fn extract_http_host_fast(url_str: &str) -> Option<String> {
    let rest = url_str
        .strip_prefix("https://")
        .or_else(|| url_str.strip_prefix("http://"))
        .or_else(|| url_str.strip_prefix("HTTPS://"))
        .or_else(|| url_str.strip_prefix("HTTP://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.starts_with('[') {
        return None;
    }
    let host = authority.split(':').next().unwrap_or("");
    if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

// --- Recent downloads history (capped, local only, never written by a Ghost Window) ---

pub const DOWNLOAD_HISTORY_CAP: usize = 50;

pub fn downloads_history_path() -> PathBuf {
    data_dir().join("downloads.json")
}

/// Newest first, capped; downloads that were still running cannot resume after a restart.
pub fn prepare_download_history(items: &[DownloadItem]) -> Vec<DownloadItem> {
    let mut v: Vec<DownloadItem> = items.to_vec();
    v.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    v.truncate(DOWNLOAD_HISTORY_CAP);
    for d in v.iter_mut() {
        if d.state == "in_progress" || d.state == "paused" {
            d.state = "interrupted".to_string();
            d.paused = false;
            d.can_resume = false;
        }
    }
    v
}

pub fn save_download_history_to(path: &std::path::Path, items: &[DownloadItem], is_ghost: bool) -> bool {
    if is_ghost {
        return false;
    }
    let data = serde_json::to_string(&prepare_download_history(items)).unwrap_or_else(|_| "[]".into());
    write_atomic(path, data.as_bytes()).is_ok()
}

pub fn load_download_history_from(path: &std::path::Path) -> Vec<DownloadItem> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<DownloadItem>>(&s).ok())
        .map(|v| prepare_download_history(&v))
        .unwrap_or_default()
}

/// "Open file" guard: the recorded path must be an existing regular file inside the downloads
/// folder (after resolving symlinks / `..`), and not a UNC/device path.
/// Download folder from settings (absolute local path), else the system Downloads folder.
pub fn effective_download_dir(settings: &BrowserSettings) -> PathBuf {
    let custom = settings.download_dir.trim();
    if !custom.is_empty() && !custom.starts_with("\\\\") && !custom.contains('\0') {
        let p = PathBuf::from(custom);
        if p.is_absolute() && (p.is_dir() || fs::create_dir_all(&p).is_ok()) {
            return p;
        }
    }
    dirs::download_dir().unwrap_or_else(|| data_dir().join("Downloads"))
}

pub fn is_safe_download_open_path(recorded: &str, downloads_dir: &std::path::Path) -> Option<PathBuf> {
    let t = recorded.trim();
    if t.is_empty() || t.contains('\0') || t.starts_with("\\\\") {
        return None;
    }
    let canon = fs::canonicalize(t).ok()?;
    let base = fs::canonicalize(downloads_dir).ok()?;
    let meta = fs::symlink_metadata(&canon).ok()?;
    (meta.is_file() && canon.starts_with(&base)).then_some(canon)
}

#[cfg(test)]
mod download_history_tests {
    use super::*;

    #[test]
    fn os_protocol_handlers_are_blocked_but_web_schemes_are_not() {
        for bad in [
            "ms-msdt:/id PCWDiagnostic", "MS-SETTINGS:privacy", "search-ms:query=x", "ms-officecmd:{}", "shell:startup",
            "smb://evil/share", "apt:evilpkg", "file:///C:/Windows/win.ini", "javascript:alert(1)", r"\\evil\share",
            "data:text/html,<script>1</script>",
            "data:image/svg+xml,<svg onload=alert(1)>",
            "java\nscript:alert(1)",
            "\tfile:///etc/passwd",
        ] {
            assert!(is_blocked_navigation_scheme(bad), "{bad}");
        }
        for ok in ["https://example.com", "http://example.com", "mailto:a@b.c", "tel:123", "about:blank", "moon://newtab", "data:image/png;base64,AA=="] {
            assert!(!is_blocked_navigation_scheme(ok), "{ok}");
        }
    }

    fn item(id: &str, ts: i64, state: &str, path: &str) -> DownloadItem {
        DownloadItem {
            id: id.into(),
            filename: format!("{id}.bin"),
            path: path.into(),
            url: "https://example.com/f".into(),
            bytes_received: 1,
            total_bytes: 1,
            state: state.into(),
            can_resume: true,
            paused: state == "paused",
            started_at: ts,
            user_chosen: false,
        }
    }

    #[test]
    fn history_is_capped_newest_first_and_persists() {
        let dir = std::env::temp_dir().join(format!("mb_dlhist_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("downloads.json");
        let items: Vec<_> = (0..60).map(|i| item(&format!("d{i}"), i, if i == 59 { "in_progress" } else { "completed" }, "")).collect();
        assert!(save_download_history_to(&p, &items, false));
        let back = load_download_history_from(&p);
        assert_eq!(back.len(), DOWNLOAD_HISTORY_CAP);
        assert_eq!(back[0].id, "d59");
        assert_eq!(back[0].state, "interrupted");
        assert!(!back[0].can_resume);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ghost_window_never_writes_history() {
        let dir = std::env::temp_dir().join(format!("mb_dlghost_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("downloads.json");
        assert!(!save_download_history_to(&p, &[item("g", 1, "completed", "")], true));
        assert!(!p.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_path_must_be_a_file_inside_downloads() {
        let root = std::env::temp_dir().join(format!("mb_dlopen_{}", std::process::id()));
        let dl = root.join("Downloads");
        fs::create_dir_all(&dl).unwrap();
        let inside = dl.join("ok.txt");
        fs::write(&inside, b"x").unwrap();
        let outside = root.join("secret.txt");
        fs::write(&outside, b"x").unwrap();
        assert!(is_safe_download_open_path(inside.to_str().unwrap(), &dl).is_some());
        assert!(is_safe_download_open_path(outside.to_str().unwrap(), &dl).is_none());
        let trav = format!("{}{}..{}secret.txt", dl.display(), std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR);
        assert!(is_safe_download_open_path(&trav, &dl).is_none());
        assert!(is_safe_download_open_path(dl.to_str().unwrap(), &dl).is_none(), "directories are not opened");
        assert!(is_safe_download_open_path("\\\\server\\share\\x.exe", &dl).is_none());
        assert!(is_safe_download_open_path("", &dl).is_none());
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod middle_click_setting_tests {
    use super::*;

    #[test]
    fn middle_click_background_defaults_to_true_and_round_trips() {
        let d = BrowserSettings::default();
        assert!(d.middle_click_open_in_background);
        // Older saved settings without the field load as enabled
        let mut v = serde_json::to_value(&d).unwrap();
        v.as_object_mut().unwrap().remove("middle_click_open_in_background");
        let loaded: BrowserSettings = serde_json::from_value(v).unwrap();
        assert!(loaded.middle_click_open_in_background);
        // Toggled off and saved: stays off after reload
        let mut off = d.clone();
        off.middle_click_open_in_background = false;
        let json = serde_json::to_string(&off).unwrap();
        let back: BrowserSettings = serde_json::from_str(&json).unwrap();
        assert!(!back.middle_click_open_in_background);
    }
}

#[cfg(test)]
mod phase2_state_tests {
    use super::*;

    #[test]
    fn closed_tab_keeps_workspace_and_container() {
        let ct = ClosedTab {
            url: "https://example.com/".into(),
            title: "Example".into(),
            pinned: true,
            group_id: Some("g1".into()),
            workspace_id: "work".into(),
            container_id: Some("banking".into()),
        };
        let mut tab = TabMeta::new(ct.url.clone(), false, false);
        tab.title = ct.title.clone();
        tab.pinned = ct.pinned;
        tab.group_id = ct.group_id.clone();
        tab.workspace_id = ct.workspace_id.clone();
        tab.container_id = ct.container_id.clone();
        assert_eq!(tab.workspace_id, "work");
        assert_eq!(tab.container_id.as_deref(), Some("banking"));
        assert!(tab.pinned);
    }

    #[test]
    fn satellite_engine_dir_rejects_traversal() {
        assert!(satellite_engine_dir("win-12").is_some());
        assert!(satellite_engine_dir("../etc").is_none());
        assert!(satellite_engine_dir("a/b").is_none());
        let dir = satellite_engine_dir("sat_ok").unwrap();
        assert!(dir.ends_with("satellite-engines/sat_ok") || dir.ends_with("satellite-engines\\sat_ok"));
    }

    #[test]
    fn sanitizes_container_ids_and_rejects_traversal() {
        assert_eq!(sanitize_container_id("Work"), Some("work".to_string()));
        assert_eq!(sanitize_container_id("my_shop-2"), Some("my_shop-2".to_string()));
        assert_eq!(sanitize_container_id(""), None);
        assert_eq!(sanitize_container_id("../escape"), None);
        assert_eq!(sanitize_container_id("a/b"), None);
        assert_eq!(sanitize_container_id("a\\b"), None);
        assert_eq!(sanitize_container_id("has space"), None);
        assert_eq!(sanitize_container_id(&"a".repeat(33)), None);
    }

    #[test]
    fn resolves_container_data_dir_lazily() {
        let dir = container_data_dir("Banking").expect("valid container id");
        assert!(dir.ends_with(std::path::Path::new("containers").join("banking")));
        assert!(container_data_dir("../bad").is_none());
    }

    #[test]
    fn default_workspaces_and_containers_present() {
        let ws = default_workspaces();
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].id, "general");
        let cs = default_containers();
        assert_eq!(cs.len(), 4);
        assert!(cs.iter().any(|c| c.id == "personal"));
        assert!(cs.iter().any(|c| c.id == "work"));
        assert!(cs.iter().any(|c| c.id == "shopping"));
        assert!(cs.iter().any(|c| c.id == "banking"));
    }
}

#[cfg(test)]
mod wave5_persist_and_host_tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_previous_contents() {
        let dir = std::env::temp_dir().join(format!("mb_atomic_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("state.json");
        write_atomic(&path, b"{\"v\":1}").unwrap();
        write_atomic(&path, b"{\"v\":2}").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"v\":2}");
        assert!(!dir.join("state.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fast_host_extract_matches_url_parser_for_plain_http_urls() {
        for url in [
            "https://Example.COM/path?q=1",
            "http://cdn.example.com:8080/a.js",
            "https://sub.example.co.uk/",
        ] {
            let parsed = url::Url::parse(url).unwrap().host_str().unwrap().to_lowercase();
            assert_eq!(extract_host(url).as_deref(), Some(parsed.as_str()), "{url}");
        }
        assert_eq!(extract_host("https://user@example.com/"), Some("example.com".into()));
        assert_eq!(
            extract_host("https://[::1]/"),
            url::Url::parse("https://[::1]/").ok().and_then(|u| u.host_str().map(|h| h.to_lowercase()))
        );
        assert!(extract_host("not a url").is_none());
    }

    #[test]
    fn stale_tmp_files_are_removed_without_touching_real_state() {
        let dir = std::env::temp_dir().join(format!("mb_tmpclean_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let stale = dir.join("state.json.tmp");
        let keep = dir.join("state.json");
        fs::write(&stale, b"partial").unwrap();
        fs::write(&keep, b"{}").unwrap();
        assert_eq!(remove_tmp_files(&dir), 1);
        assert!(!stale.exists());
        assert!(keep.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn current_process_is_reported_alive() {
        assert!(pid_is_alive(std::process::id()));
        assert!(!pid_is_alive(0));
    }
}