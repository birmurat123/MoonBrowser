use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::RwLock;

use crate::privacy::{classify_blocked_request, is_cname_cloaked_tracker, BlockCategory};
use crate::state::{data_dir, extract_host};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Core,
    Annoyances,
    EasyPrivacy,
    PrivacyAndMalware,
    CookieBanners,
}

pub const LIST_SOURCES: &[(&str, &str, ListKind)] = &[
    // Core Ad Blocking
    (
        "easylist.txt",
        "https://easylist.to/easylist/easylist.txt",
        ListKind::Core,
    ),
    (
        "ublock-filters.txt",
        "https://ublockorigin.github.io/uAssets/filters/filters.txt",
        ListKind::Core,
    ),
    (
        "ublock-quick-fixes.txt",
        "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt",
        ListKind::Core,
    ),
    (
        "ublock-unbreak.txt",
        "https://ublockorigin.github.io/uAssets/filters/unbreak.txt",
        ListKind::Core,
    ),
    (
        "peter-lowe.txt",
        "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext",
        ListKind::Core,
    ),
    // Privacy & Tracker Blocking (all ON by default in v1.1)
    (
        "easyprivacy.txt",
        "https://easylist.to/easylist/easyprivacy.txt",
        ListKind::EasyPrivacy,
    ),
    (
        "ublock-privacy.txt",
        "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
        ListKind::PrivacyAndMalware,
    ),
    (
        "adguard-tracking-servers.txt",
        "https://raw.githubusercontent.com/AdguardTeam/AdguardFilters/master/SpywareFilter/sections/tracking_servers.txt",
        ListKind::PrivacyAndMalware,
    ),
    (
        "adguard-tracking-firstparty.txt",
        "https://raw.githubusercontent.com/AdguardTeam/AdguardFilters/master/SpywareFilter/sections/tracking_servers_firstparty.txt",
        ListKind::PrivacyAndMalware,
    ),
    (
        "adguard-tracking-url.txt",
        "https://raw.githubusercontent.com/AdguardTeam/AdguardFilters/master/SpywareFilter/sections/general_url.txt",
        ListKind::PrivacyAndMalware,
    ),
    (
        "urlhaus-malware-domains.txt",
        "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-domains-online.txt",
        ListKind::PrivacyAndMalware,
    ),
    // Annoyances & Cookie Banners (ON by default in v1.1)
    (
        "ublock-annoyances.txt",
        "https://ublockorigin.github.io/uAssets/filters/annoyances-others.txt",
        ListKind::Annoyances,
    ),
    (
        "ublock-cookies.txt",
        "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt",
        ListKind::CookieBanners,
    ),
    (
        "easylist-cookie.txt",
        "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
        ListKind::CookieBanners,
    ),
];

/// Built-in starter filter list so ad, tracker, fingerprinter, and cookie-banner blocking
/// works immediately offline / on first launch and against local test pages.
const BUNDLED_STARTER_RULES: &str = r#"
! MoonBrowser v1.1 bundled starter rules (Ads + Trackers + Fingerprinters + Cookie Banners + Promos)
||doubleclick.net^
||googlesyndication.com^
||googleadservices.com^
||pagead2.googlesyndication.com^
||adservice.google.com^
||securepubads.g.doubleclick.net^
||tpc.googlesyndication.com^
||amazon-adsystem.com^
||adnxs.com^
||criteo.com^
||criteo.net^
||taboola.com^
||outbrain.com^
||pubmatic.com^
||rubiconproject.com^
||openx.net^
||casalemedia.com^
||adform.net^
||moatads.com^
||scorecardresearch.com^
||quantserve.com^
||advertising.com^
||adsrvr.org^
||mediavine.com^
||adthrive.com^
||zedo.com^
||popads.net^
||propellerads.com^
||exoclick.com^
||revcontent.com^
||mgid.com^
||sharethrough.com^
||indexww.com^
||33across.com^
||smartadserver.com^
||yieldmo.com^
||teads.tv^
||triplelift.com^
||ads.yahoo.com^
||ad.doubleclick.net^
||stats.g.doubleclick.net^
||youtube.com/api/stats/ads^
||youtube.com/pagead/^
||youtube.com/ptracking^
! Major Analytics & Cross-Site Trackers
||google-analytics.com^
||analytics.google.com^
||googletagmanager.com^
||ssl.google-analytics.com^
||connect.facebook.net^$third-party
||pixel.facebook.com^
||facebook.com/tr^
||analytics.tiktok.com^
||ads-twitter.com^
||analytics.twitter.com^
||static.ads-twitter.com^
||bat.bing.com^
||clarity.ms^
||hotjar.com^
||hotjar.io^
||mixpanel.com^
||cdn.mxpnl.com^
||api.segment.io^
||cdn.segment.com^
||api.amplitude.com^
||cdn.amplitude.com^
||heapanalytics.com^
||fullstory.com^
||mouseflow.com^
||crazyegg.com^
||luckyorange.com^
||inspectlet.com^
||chartbeat.com^
||chartbeat.net^
||parsely.com^
||omtrdc.net^
||2o7.net^
||demdex.net^
||everesttech.net^
||krxd.net^
||bluekai.com^
||exelator.com^
||mathtag.com^
||adsymptotic.com^
||bounceexchange.com^
||hs-analytics.net^
||hs-scripts.com^
||mktoresp.com^
||pardot.com^
||mc.yandex.ru^
||eulerian.net^
||at-o.net^
||tagcommander.com^
||branch.io^
||adjust.com^
||appsflyer.com^
||kochava.com^
||singular.net^
||nr-data.net^
||js-agent.newrelic.com^
||browser.sentry-cdn.com^
! Known Fingerprinting Scripts & Sync Trackers
||fpcdn.io^
||fpnpmcdn.net^
||cdn.jsdelivr.net/npm/@fingerprintjs/^
||unpkg.com/@fingerprintjs/^
||h.online-metrix.net^
||online-metrix.net^
||siftscience.com^
||cdn.sift.com^
||id5-sync.com^
||rlcdn.com^
||pippio.com^
||tapad.com^
||bluecava.com^
/fingerprintjs
/fingerprint2.
/fpjs.
/clientjs.
/evercookie
! Cookie Consent / CMP Scripts
||cdn.cookielaw.org^
||geolocation.onetrust.com^
||consent.cookiebot.com^
||consentcdn.cookiebot.com^
||consent.trustarc.com^
||sdk.privacy-center.org^
||app.usercentrics.eu^
||cmp.osano.com^
||cdn-cookieyes.com^
||cdn.consentmanager.net^
||quantcast.mgr.consensu.org^
||fundingchoicesmessages.google.com^
! Generic Ad / Tracker Paths
/pagead/js/adsbygoogle.js
/js/widget/ads.js
/js/pagead.js
/ads.js$script
/pagead.js$script
/ads/banner.js
/adserver/
/ad-banner.
/advertisement.js
/tracking-pixel.gif
/tracker/collect.js
/analytics/beacon.js
/telemetry/ping.js
! Extended Ads, Error Trackers, Social, Mix & OEM Telemetry (built-in always-block)
||steadfastsystem.com^
||adtago.s3.amazonaws.com^
||analyticsengine.s3.amazonaws.com^
||analytics.s3.amazonaws.com^
||advice-ads.s3.amazonaws.com^
||pagead2.googleadservices.com^
||afs.googlesyndication.com^
||static.doubleclick.net^
||m.doubleclick.net^
||mediavisor.doubleclick.net^
||ads30.adcolony.com^
||adc3-launch.adcolony.com^
||events3alt.adcolony.com^
||wd.adcolony.com^
||static.media.net^
||media.net^
||click.googleanalytics.com^
||freshmarketer.com^
||claritybt.freshmarketer.com^
||fwtracks.freshmarketer.com^
||upload.luckyorange.net^
||cs.luckyorange.net^
||settings.luckyorange.net^
||stats.wp.com^
||notify.bugsnag.com^
||sessions.bugsnag.com^
||api.bugsnag.com^
||app.bugsnag.com^
||app.getsentry.com^
||an.facebook.com^
||ads-api.twitter.com^
||ads.linkedin.com^
||analytics.pointdrive.linkedin.com^
||ads.pinterest.com^
||log.pinterest.com^
||trk.pinterest.com^
||events.reddit.com^
||events.redditmedia.com^
||ads.youtube.com^
||ads-api.tiktok.com^
||ads-sg.tiktok.com^
||analytics-sg.tiktok.com^
||business-api.tiktok.com^
||ads.tiktok.com^$third-party
||log.byteoversea.com^
||analytics.yahoo.com^
||geo.yahoo.com^
||udcm.yahoo.com^
||analytics.query.yahoo.com^
||partnerads.ysm.yahoo.com^
||log.fc.yahoo.com^
||gemini.yahoo.com^
||adtech.yahooinc.com^
||extmaps-api.yandex.net^
||appmetrica.yandex.ru^
||adfstat.yandex.ru^
||metrika.yandex.ru^
||offerwall.yandex.net^
||adfox.yandex.ru^
||auction.unityads.unity3d.com^
||webview.unityads.unity3d.com^
||config.unityads.unity3d.com^
||adserver.unityads.unity3d.com^
||iot-eu-logser.realme.com^
||iot-logser.realme.com^
||bdapi-ads.realmemobile.com^
||bdapi-in-ads.realmemobile.com^
||api.ad.xiaomi.com^
||data.mistat.xiaomi.com^
||data.mistat.india.xiaomi.com^
||data.mistat.rus.xiaomi.com^
||sdkconfig.ad.xiaomi.com^
||sdkconfig.ad.intl.xiaomi.com^
||tracking.rus.miui.com^
||adsfs.oppomobile.com^
||adx.ads.oppomobile.com^
||ck.ads.oppomobile.com^
||data.ads.oppomobile.com^
||metrics.data.hicloud.com^
||metrics2.data.hicloud.com^
||grs.hicloud.com^
||logservice.hicloud.com^
||logservice1.hicloud.com^
||logbak.hicloud.com^
||click.oneplus.cn^
||samsungads.com^
||smetrics.samsung.com^
||nmetrics.samsung.com^
||analytics-api.samsunghealthcn.com^
||iadsdk.apple.com^
||metrics.icloud.com^
||metrics.mzstatic.com^
||api-adservices.apple.com^
||books-analytics-events.apple.com^
||weather-analytics-events.apple.com^
||notes-analytics-events.apple.com^
! Cosmetic Ad Hiding
##.ad-banner
##.ad-slot
##.ad-container
##.adsbox
##.adsbygoogle
##.sponsored-ad
##.promo-banner-ad
###ad-banner
###ad-container
###google_ads_iframe
##[data-ad-slot]
##[data-testid="ad-banner"]
##ytd-ad-slot-renderer
##ytd-in-feed-ad-layout-renderer
##ytd-promoted-sparkles-web-renderer
###player-ads
###masthead-ad
! Cosmetic Cookie Consent Banners
###onetrust-banner-sdk
###onetrust-consent-sdk
###CybotCookiebotDialog
###CybotCookiebotDialogBodyUnderlay
###didomi-host
###qc-cmp2-container
##.osano-cm-window
###truste-consent-track
##.fc-consent-root
###cookie-banner
###cookie-consent
###cookie-notice
##.cookie-banner
##.cookie-consent-banner
##.cc-window
##[data-testid="cookie-banner"]
! Built-in Google Chrome / homepage / stay-signed-in promo & YouTube nag blockers
||ogs.google.com/widget/callout^
||ogs.google.co.jp/widget/callout^
||ogs.google.*/widget/callout^
google.*##iframe[name="callout"]
google.*##iframe[src*="/widget/callout"]
google.*##[aria-describedby="promo_desc_id"]
google.*###app > div.visible > div[role="dialog"][jsaction^="focusout:promotion.dismiss;"]
google.*##div[jsname="wA2P2b"][data-li=""]
google.*##div.nD2EKb.VEELad
google.*##div[jscontroller="MaoVMd"][jsdata*="nTLyye;"]
google.*###promos
google.*###gb-promo
google.*##mobile-promo
mail.google.com###sdppromo
mail.google.com###speedbump
chromewebstore.google.com##[role="dialog"][aria-labelledby="promo-header"]
youtube.com##ytd-mealbar-promo-renderer
youtube.com##ytm-mealbar-promo-renderer
youtube.com##yt-mealbar-promo-renderer
youtube.com##ytd-banner-promo-renderer
youtube.com##ytd-popup-container > .ytd-popup-container > #contentWrapper > .ytd-popup-container[position-type="OPEN_POPUP_POSITION_BOTTOMLEFT"]
"#;

#[cfg(target_os = "linux")]
pub(crate) fn raw_starter_rules() -> &'static str {
    BUNDLED_STARTER_RULES
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FilterListsMeta {
    pub last_updated: i64,
    pub total_rules: usize,
    pub loaded_lists: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ListConfig {
    pub annoyances: bool,
    pub easyprivacy: bool,
    pub privacy_and_malware: bool,
    pub cookie_banners: bool,
}

impl Default for ListConfig {
    fn default() -> Self {
        Self {
            annoyances: true,
            easyprivacy: true,
            privacy_and_malware: true,
            cookie_banners: true,
        }
    }
}

const MAX_CUSTOM_LIST_BYTES: usize = 10 * 1024 * 1024; // 10 MB cap per custom filter list

fn is_disallowed_filter_host(parsed: &url::Url) -> bool {
    let Some(host) = parsed.host() else { return true; };
    match host {
        url::Host::Domain(d) => {
            let dl = d.to_ascii_lowercase();
            dl.is_empty() || dl == "localhost" || dl.ends_with(".localhost") || dl.ends_with(".local")
        }
        url::Host::Ipv4(ip) => {
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_multicast()
        }
        url::Host::Ipv6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ((ip.segments()[0] & 0xfe00) == 0xfc00)
                || ((ip.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

pub fn validate_custom_list_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err("Please enter a valid HTTPS filter list URL.".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| "Invalid URL format.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Only HTTPS filter list URLs are allowed.".to_string());
    }
    if is_disallowed_filter_host(&parsed) {
        return Err("Local or private network filter list URLs are not allowed.".to_string());
    }
    Ok(parsed.to_string())
}

pub fn custom_list_filename(url: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(url.as_bytes());
    let digest = h.finalize();
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("custom_{hex}.txt")
}

pub struct AdBlockManager {
    engine: RwLock<Engine>,
    enabled: RwLock<bool>,
    config: RwLock<ListConfig>,
    custom_urls: RwLock<Vec<String>>,
    disabled_domains: RwLock<HashSet<String>>,
    meta: RwLock<FilterListsMeta>,
}

impl AdBlockManager {
    pub fn new(enabled: bool, config: ListConfig, mut disabled_domains: HashSet<String>) -> Self {
        disabled_domains.shrink_to_fit();
        let (engine, meta) = build_engine_from_disk(config, &[]);
        Self {
            engine: RwLock::new(engine),
            enabled: RwLock::new(enabled),
            config: RwLock::new(config),
            custom_urls: RwLock::new(Vec::new()),
            disabled_domains: RwLock::new(disabled_domains),
            meta: RwLock::new(meta),
        }
    }

    /// Ultra-fast cold-start constructor (<1 ms): loads only bundled starter rules synchronously.
    /// Call reload_from_disk() on a background thread after first paint to load all 221k+ rules
    /// (with pre-compiled binary engine_v1.dat cache for ~20 ms background hydration).
    pub fn new_lazy(
        enabled: bool,
        config: ListConfig,
        mut disabled_domains: HashSet<String>,
        mut custom_urls: Vec<String>,
    ) -> Self {
        disabled_domains.shrink_to_fit();
        custom_urls.shrink_to_fit();
        let (engine, meta) = build_starter_engine();
        Self {
            engine: RwLock::new(engine),
            enabled: RwLock::new(enabled),
            config: RwLock::new(config),
            custom_urls: RwLock::new(custom_urls),
            disabled_domains: RwLock::new(disabled_domains),
            meta: RwLock::new(meta),
        }
    }

    pub fn set_custom_urls(&self, mut urls: Vec<String>) -> bool {
        urls.shrink_to_fit();
        let changed = {
            let mut cur = self.custom_urls.write().unwrap();
            if *cur == urls {
                false
            } else {
                *cur = urls;
                true
            }
        };
        if changed {
            self.reload_from_disk();
        }
        changed
    }

    pub fn custom_urls_snapshot(&self) -> Vec<String> {
        self.custom_urls.read().unwrap().clone()
    }

    pub async fn fetch_custom_list_online(&self, raw_url: &str) -> Result<String, String> {
        let url = validate_custom_list_url(raw_url)?;
        let client = reqwest::Client::builder()
            .https_only(true)
            .user_agent("MoonBrowser/1.1")
            .timeout(std::time::Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 {
                    attempt.error("Too many redirects while fetching filter list.")
                } else if attempt.url().scheme() == "https" && !is_disallowed_filter_host(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("Blocked redirect to non-HTTPS or local/private host.")
                }
            }))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;
        let mut resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Failed to fetch filter list: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Server returned HTTP {}", resp.status().as_u16()));
        }
        if let Some(len) = resp.content_length() {
            if len as usize > MAX_CUSTOM_LIST_BYTES {
                return Err("Filter list exceeds the 10 MB size limit.".to_string());
            }
        }
        let mut buf: Vec<u8> = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Download error: {e}"))? {
            if buf.len() + chunk.len() > MAX_CUSTOM_LIST_BYTES {
                return Err("Filter list exceeds the 10 MB size limit.".to_string());
            }
            buf.extend_from_slice(&chunk);
        }
        let text = String::from_utf8_lossy(&buf).to_string();
        if text.trim().is_empty() {
            return Err("Filter list is empty.".to_string());
        }
        let dir = lists_dir();
        let _ = fs::create_dir_all(&dir);
        let fname = custom_list_filename(&url);
        crate::state::write_atomic(&dir.join(fname), text.as_bytes())
            .map_err(|e| format!("Could not save filter list: {e}"))?;
        Ok(url)
    }

    pub async fn refresh_custom_lists_online(&self) -> Result<FilterListsMeta, String> {
        let urls = self.custom_urls_snapshot();
        for u in &urls {
            let _ = self.fetch_custom_list_online(u).await;
        }
        self.reload_from_disk();
        Ok(self.meta())
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut e) = self.enabled.write() {
            *e = enabled;
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.read().map(|v| *v).unwrap_or(true)
    }

    pub fn update_list_config(&self, new_cfg: ListConfig) -> bool {
        let changed = {
            let mut cur = self.config.write().unwrap();
            let diff = cur.annoyances != new_cfg.annoyances
                || cur.easyprivacy != new_cfg.easyprivacy
                || cur.privacy_and_malware != new_cfg.privacy_and_malware
                || cur.cookie_banners != new_cfg.cookie_banners;
            *cur = new_cfg;
            diff
        };
        if changed {
            self.reload_from_disk();
        }
        changed
    }

    pub fn list_config(&self) -> ListConfig {
        self.config.read().map(|c| *c).unwrap_or_default()
    }

    pub fn is_domain_disabled(&self, host: &str) -> bool {
        let Ok(set) = self.disabled_domains.read() else {
            return false;
        };
        if set.is_empty() {
            return false;
        }
        if host.bytes().all(|b| !b.is_ascii_uppercase()) {
            set.contains(host)
        } else {
            set.contains(&host.to_ascii_lowercase())
        }
    }

    pub fn is_active_for_url(&self, page_url: &str) -> bool {
        if !self.is_enabled() {
            return false;
        }
        if let Some(host) = extract_host(page_url) {
            if self.is_domain_disabled(&host) {
                return false;
            }
        }
        true
    }

    pub fn toggle_domain(&self, host: &str) -> bool {
        let lower = host.to_ascii_lowercase();
        let mut set = self.disabled_domains.write().unwrap();
        if set.remove(&lower) {
            set.shrink_to_fit();
            true // now blocking
        } else {
            set.insert(lower);
            false // now disabled on this site
        }
    }

    pub fn disabled_domains_snapshot(&self) -> HashSet<String> {
        self.disabled_domains
            .read()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn meta(&self) -> FilterListsMeta {
        self.meta.read().map(|m| m.clone()).unwrap_or_default()
    }

    /// Check if a network request should be blocked, returning the category for Shield panel counts.
    pub fn check_request(
        &self,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
    ) -> Option<BlockCategory> {
        if !self.is_active_for_url(source_url) {
            return None;
        }
        // Never block main top-level document navigation so user pages always load
        if resource_type == "document" {
            return None;
        }

        // Check CNAME-cloaked first-party tracking subdomains (non-blocking cached DNS lookup)
        if let (Some(req_host), Some(src_host)) =
            (extract_host(request_url), extract_host(source_url))
        {
            if is_cname_cloaked_tracker(&req_host, &src_host) {
                return Some(BlockCategory::Tracker);
            }
        }

        let req = Request::new(request_url, source_url, resource_type, "GET").ok()?;
        let blocked = self
            .engine
            .read()
            .map(|engine| engine.check_network_request(&req).should_block())
            .unwrap_or(false);
        if blocked {
            Some(classify_blocked_request(request_url, false))
        } else {
            None
        }
    }

    pub fn should_block(&self, request_url: &str, source_url: &str, resource_type: &str) -> bool {
        self.check_request(request_url, source_url, resource_type)
            .is_some()
    }

    pub fn cosmetic_selectors_for_url(&self, page_url: &str) -> Vec<String> {
        if !self.is_active_for_url(page_url) {
            return Vec::new();
        }
        let cfg = self.list_config();
        if let Ok(engine) = self.engine.read() {
            let res = engine.url_cosmetic_resources(page_url);
            let mut out: Vec<String> = res
                .hide_selectors
                .into_iter()
                .filter(|s| is_safe_css_selector(s))
                .collect();
            const DEFAULT_COSMETIC: &[&str] = &[
                ".ad-banner",
                ".ad-slot",
                ".ad-container",
                ".adsbox",
                ".adsbygoogle",
                ".sponsored-ad",
                "#ad-banner",
                "#ad-container",
                "[data-ad-slot]",
            ];
            const COOKIE_COSMETIC: &[&str] = &[
                "#onetrust-banner-sdk",
                "#CybotCookiebotDialog",
                "#didomi-host",
                "#qc-cmp2-container",
                ".osano-cm-window",
                "#cookie-banner",
                "#cookie-consent",
                ".cookie-banner",
                ".cookie-consent-banner",
                ".cc-window",
            ];
            let extra = if cfg.cookie_banners {
                DEFAULT_COSMETIC.len() + COOKIE_COSMETIC.len()
            } else {
                DEFAULT_COSMETIC.len()
            };
            out.reserve(extra);
            for &s in DEFAULT_COSMETIC {
                if !res.exceptions.contains(s) && !out.iter().any(|x| x == s) {
                    out.push(s.to_string());
                }
            }
            if cfg.cookie_banners {
                for &s in COOKIE_COSMETIC {
                    if !res.exceptions.contains(s) && !out.iter().any(|x| x == s) {
                        out.push(s.to_string());
                    }
                }
            }
            out.shrink_to_fit();
            out
        } else {
            Vec::new()
        }
    }

    pub fn reload_from_disk(&self) {
        let cfg = self.list_config();
        let custom = self.custom_urls_snapshot();
        let (new_engine, new_meta) = build_engine_from_disk(cfg, &custom);
        if let Ok(mut e) = self.engine.write() {
            *e = new_engine;
        }
        if let Ok(mut m) = self.meta.write() {
            *m = new_meta;
        }
    }

    pub fn needs_daily_update(&self) -> bool {
        let meta = self.meta();
        let now = crate::state::unix_now();
        if meta.last_updated == 0 || (now - meta.last_updated) >= 86_400 {
            return true;
        }
        self.has_missing_enabled_lists()
    }

    pub fn has_missing_enabled_lists(&self) -> bool {
        let dir = lists_dir();
        let cfg = self.list_config();
        for (filename, _url, kind) in LIST_SOURCES {
            if !list_enabled(*kind, cfg) {
                continue;
            }
            if !dir.join(filename).exists() {
                return true;
            }
        }
        false
    }

    pub async fn update_lists_online(&self) -> Result<FilterListsMeta, String> {
        let dir = lists_dir();
        let _ = fs::create_dir_all(&dir);
        let client = reqwest::Client::builder()
            .user_agent("MoonBrowser/1.1")
            .timeout(std::time::Duration::from_secs(25))
            .build()
            .map_err(|e| format!("HTTP client error: {}", e))?;

        let cfg = self.list_config();
        let mut downloaded_any = false;

        for (filename, url, kind) in LIST_SOURCES {
            if !list_enabled(*kind, cfg) {
                continue;
            }
            if let Ok(resp) = client.get(*url).send().await {
                if resp.status().is_success() {
                    if let Ok(text) = resp.text().await {
                        if text.len() > 200 {
                            let _ = crate::state::write_atomic(&dir.join(filename), text.as_bytes());
                            downloaded_any = true;
                        }
                    }
                }
            }
        }

        let custom_urls = self.custom_urls_snapshot();
        for u in &custom_urls {
            if self.fetch_custom_list_online(u).await.is_ok() {
                downloaded_any = true;
            }
        }

        if downloaded_any {
            let now = crate::state::unix_now();
            let ts_path = dir.join("last_updated.txt");
            let _ = fs::write(ts_path, now.to_string());
        }

        self.reload_from_disk();
        Ok(self.meta())
    }
}

fn lists_dir() -> PathBuf {
    data_dir().join("lists")
}

fn list_enabled(kind: ListKind, cfg: ListConfig) -> bool {
    match kind {
        ListKind::Core => true,
        ListKind::Annoyances => cfg.annoyances,
        ListKind::EasyPrivacy => cfg.easyprivacy,
        ListKind::PrivacyAndMalware => cfg.privacy_and_malware,
        ListKind::CookieBanners => cfg.cookie_banners,
    }
}

pub fn is_safe_css_selector(sel: &str) -> bool {
    let s = sel.trim();
    if s.is_empty() || s.contains("</style") {
        return false;
    }
    for bad in [
        ":style(",
        ":has-text(",
        ":-abp-",
        ":upward(",
        ":xpath(",
        ":matches-css(",
        ":remove(",
        ":min-text-length(",
        ":watch-attr(",
    ] {
        if s.contains(bad) {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EngineCacheMeta {
    fingerprint: String,
    meta: FilterListsMeta,
}

fn build_starter_engine() -> (Engine, FilterListsMeta) {
    let mut filter_set = FilterSet::new(false);
    let total_rules = BUNDLED_STARTER_RULES.lines().count();
    filter_set.add_filter_list(BUNDLED_STARTER_RULES.to_string(), ParseOptions::default());
    let last_updated = fs::read_to_string(lists_dir().join("last_updated.txt"))
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    (
        Engine::new_with_filter_set(filter_set),
        FilterListsMeta {
            last_updated,
            total_rules,
            loaded_lists: vec!["bundled-starter".to_string()],
        },
    )
}

fn compute_lists_cache_fingerprint(dir: &PathBuf, cfg: ListConfig, custom_urls: &[String], last_updated: i64) -> String {
    let mut fp = format!(
        "v1|{}|{}|{}|{}|{}|{}",
        cfg.annoyances as u8,
        cfg.easyprivacy as u8,
        cfg.privacy_and_malware as u8,
        cfg.cookie_banners as u8,
        last_updated,
        BUNDLED_STARTER_RULES.len()
    );
    for (filename, _url, kind) in LIST_SOURCES {
        if !list_enabled(*kind, cfg) {
            continue;
        }
        let sz = fs::metadata(dir.join(filename)).map(|m| m.len()).unwrap_or(0);
        if sz > 0 {
            fp.push('|');
            fp.push_str(filename);
            fp.push(':');
            fp.push_str(&sz.to_string());
        }
    }
    for u in custom_urls {
        let fname = custom_list_filename(u);
        let sz = fs::metadata(dir.join(&fname)).map(|m| m.len()).unwrap_or(0);
        if sz > 0 {
            fp.push('|');
            fp.push_str(&fname);
            fp.push(':');
            fp.push_str(&sz.to_string());
        }
    }
    fp
}

fn build_engine_from_disk(cfg: ListConfig, custom_urls: &[String]) -> (Engine, FilterListsMeta) {
    let dir = lists_dir();
    let last_updated = fs::read_to_string(dir.join("last_updated.txt"))
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    let cache_fp = compute_lists_cache_fingerprint(&dir, cfg, custom_urls, last_updated);
    let cache_dat = dir.join("engine_v1.dat");
    let cache_meta_path = dir.join("engine_v1.meta.json");

    // Fast path: deserialize pre-compiled binary adblock engine (~20 ms vs ~600 ms text parsing!)
    if let (Ok(meta_raw), Ok(dat_bytes)) = (
        fs::read_to_string(&cache_meta_path),
        fs::read(&cache_dat),
    ) {
        if let Ok(cm) = serde_json::from_str::<EngineCacheMeta>(&meta_raw) {
            if cm.fingerprint == cache_fp && !dat_bytes.is_empty() {
                let mut engine = Engine::default();
                if engine.deserialize(&dat_bytes).is_ok() {
                    let mut meta = cm.meta;
                    meta.loaded_lists.shrink_to_fit();
                    return (engine, meta);
                }
            }
        }
    }

    // debug=false avoids retaining raw filter strings in RAM (huge memory win across 14 lists)
    let mut filter_set = FilterSet::new(false);
    let parse_opts = ParseOptions::default();
    let mut total_rules = 0usize;
    let mut loaded_lists = vec!["bundled-starter".to_string()];

    total_rules += BUNDLED_STARTER_RULES.lines().count();
    filter_set.add_filter_list(BUNDLED_STARTER_RULES.to_string(), parse_opts);

    for (filename, _url, kind) in LIST_SOURCES {
        if !list_enabled(*kind, cfg) {
            continue;
        }
        let path = dir.join(filename);
        if let Ok(content) = fs::read_to_string(&path) {
            let normalized = if *filename == "urlhaus-malware-domains.txt" {
                let mut out = String::with_capacity(content.len() + 4096);
                for line in content.lines() {
                    let t = line.trim();
                    if t.is_empty() || t.starts_with('#') || t.starts_with('!') {
                        continue;
                    }
                    if t.starts_with("||") {
                        out.push_str(t);
                    } else {
                        out.push_str("||");
                        out.push_str(t);
                        out.push('^');
                    }
                    out.push('\n');
                }
                out
            } else {
                content
            };
            total_rules += normalized.lines().count();
            filter_set.add_filter_list(normalized, parse_opts);
            loaded_lists.push((*filename).to_string());
        }
    }

    for u in custom_urls {
        let fname = custom_list_filename(u);
        let path = dir.join(&fname);
        if let Ok(content) = fs::read_to_string(&path) {
            total_rules += content.lines().count();
            filter_set.add_filter_list(content, parse_opts);
            loaded_lists.push(fname);
        }
    }

    loaded_lists.shrink_to_fit();
    let engine = Engine::new_with_filter_set(filter_set);
    let meta = FilterListsMeta {
        last_updated,
        total_rules,
        loaded_lists,
    };

    // Persist pre-compiled binary cache atomically so subsequent startups hydrate in ~20 ms
    let _ = fs::create_dir_all(&dir);
    let dat = engine.serialize();
    if !dat.is_empty() {
        let dat_tmp = cache_dat.with_extension("dat.tmp");
        let meta_tmp = cache_meta_path.with_extension("json.tmp");
        let cm = EngineCacheMeta {
            fingerprint: cache_fp,
            meta: meta.clone(),
        };
        if let Ok(meta_json) = serde_json::to_string(&cm) {
            if fs::write(&dat_tmp, &dat).is_ok() && fs::write(&meta_tmp, meta_json).is_ok() {
                let _ = fs::rename(&dat_tmp, &cache_dat);
                let _ = fs::rename(&meta_tmp, &cache_meta_path);
            }
        }
    }

    (engine, meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_list_url_validation_and_filename() {
        assert!(validate_custom_list_url("https://example.com/list.txt").is_ok());
        assert!(validate_custom_list_url("http://example.com/list.txt").is_err());
        assert!(validate_custom_list_url("file:///etc/passwd").is_err());
        assert!(validate_custom_list_url("https://localhost/list.txt").is_err());
        assert!(validate_custom_list_url("https://127.0.0.1/list.txt").is_err());
        assert!(validate_custom_list_url("https://192.168.1.1/list.txt").is_err());
        assert!(validate_custom_list_url("https://10.0.0.5/list.txt").is_err());
        assert!(validate_custom_list_url("not a url").is_err());
        let f1 = custom_list_filename("https://example.com/list.txt");
        let f2 = custom_list_filename("https://example.com/list.txt");
        assert_eq!(f1, f2);
        assert!(f1.starts_with("custom_") && f1.ends_with(".txt"));
    }

    #[test]
    fn blocks_ads_trackers_fingerprinters_cookie_banners_and_respects_allowlist() {
        let mgr = AdBlockManager::new(true, ListConfig::default(), HashSet::new());
        assert_eq!(
            mgr.check_request(
                "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
                "https://example.com/",
                "script"
            ),
            Some(BlockCategory::Ad)
        );
        assert_eq!(
            mgr.check_request(
                "https://www.google-analytics.com/g/collect?v=2",
                "https://example.com/",
                "xmlhttprequest"
            ),
            Some(BlockCategory::Tracker)
        );
        assert_eq!(
            mgr.check_request(
                "https://fpcdn.io/v3/abc/loader.js",
                "https://example.com/",
                "script"
            ),
            Some(BlockCategory::Fingerprinter)
        );
        assert_eq!(
            mgr.check_request(
                "https://consent.cookiebot.com/uc.js",
                "https://example.com/",
                "script"
            ),
            Some(BlockCategory::CookieBanner)
        );
        assert!(!mgr.should_block(
            "https://example.com/main.js",
            "https://example.com/",
            "script"
        ));

        // Per-site toggle
        let active = mgr.toggle_domain("example.com");
        assert!(!active);
        assert!(!mgr.should_block(
            "https://doubleclick.net/pixel.gif",
            "https://example.com/",
            "image"
        ));

        // Cosmetic selectors include ads and cookie banners
        let sels = mgr.cosmetic_selectors_for_url("https://news.site/");
        assert!(sels.iter().any(|s| s == ".ad-banner"));
        assert!(sels.iter().any(|s| s == "#onetrust-banner-sdk"));
    }

    #[test]
    fn blocks_google_chrome_promo_callout_without_breaking_google_or_gmail() {
        let mgr = AdBlockManager::new(true, ListConfig::default(), HashSet::new());
        assert!(mgr.should_block(
            "https://ogs.google.com/widget/callout?eom=1&dc=1",
            "https://www.google.com/",
            "subdocument"
        ));
        assert!(mgr.should_block(
            "https://ogs.google.co.jp/widget/callout?eom=1&dc=1",
            "https://www.google.co.jp/",
            "subdocument"
        ));
        assert!(!mgr.should_block(
            "https://ogs.google.com/widget/app/so?eom=1",
            "https://www.google.co.jp/",
            "subdocument"
        ));
        assert!(!mgr.should_block(
            "https://www.google.co.jp/search?q=moonbrowser",
            "https://www.google.co.jp/",
            "document"
        ));
        assert!(!mgr.should_block(
            "https://accounts.google.com/v3/signin/identifier",
            "https://accounts.google.com/",
            "xhr"
        ));
        let jp_sels = mgr.cosmetic_selectors_for_url("https://www.google.co.jp/");
        assert!(jp_sels.iter().any(|s| s == "iframe[name=\"callout\"]"));
        assert!(jp_sels
            .iter()
            .any(|s| s == "[aria-describedby=\"promo_desc_id\"]"));
    }

    #[test]
    fn google_sign_in_endpoints_are_never_blocked() {
        let mgr = AdBlockManager::new(true, ListConfig::default(), HashSet::new());
        let site = "https://site.example/login";
        for (url, src, ty) in [
            ("https://accounts.google.com/o/oauth2/v2/auth?client_id=1", site, "document"),
            ("https://accounts.google.com/gsi/client", site, "script"),
            ("https://accounts.google.com/gsi/button", site, "subdocument"),
            ("https://accounts.google.com/gsi/fedcm.json", site, "xhr"),
            ("https://accounts.youtube.com/accounts/CheckConnection", "https://accounts.google.com/", "subdocument"),
            ("https://oauth2.googleapis.com/token", site, "xhr"),
            ("https://apis.google.com/js/api.js", site, "script"),
            ("https://apis.google.com/js/platform.js", site, "script"),
            ("https://ssl.gstatic.com/accounts/ui/logo_2x.png", "https://accounts.google.com/", "image"),
            ("https://www.gstatic.com/_/mss/boq-identity/_/js/k=boq-identity.AccountsSignInUi.en.js", "https://accounts.google.com/", "script"),
        ] {
            assert!(!mgr.should_block(url, src, ty), "auth endpoint blocked: {url}");
        }
    }

    #[test]
    fn check_turtlecute_hosts_on_windows_lists() {
        let mgr = AdBlockManager::new(true, ListConfig::default(), HashSet::new());
        let hosts = [
            "adtago.s3.amazonaws.com", "analyticsengine.s3.amazonaws.com", "analytics.s3.amazonaws.com", "advice-ads.s3.amazonaws.com",
            "pagead2.googlesyndication.com", "adservice.google.com", "pagead2.googleadservices.com", "afs.googlesyndication.com",
            "stats.g.doubleclick.net", "ad.doubleclick.net", "static.doubleclick.net", "m.doubleclick.net", "mediavisor.doubleclick.net",
            "ads30.adcolony.com", "adc3-launch.adcolony.com", "events3alt.adcolony.com", "wd.adcolony.com",
            "static.media.net", "media.net",
            "analytics.google.com", "click.googleanalytics.com", "google-analytics.com", "ssl.google-analytics.com",
            "adm.hotjar.com", "identify.hotjar.com", "insights.hotjar.com", "script.hotjar.com", "surveys.hotjar.com", "careers.hotjar.com",
            "mouseflow.com", "cdn.mouseflow.com", "o2.mouseflow.com", "gtm.mouseflow.com", "api.mouseflow.com", "tools.mouseflow.com", "cdn-test.mouseflow.com",
            "freshmarketer.com", "claritybt.freshmarketer.com", "fwtracks.freshmarketer.com",
            "luckyorange.com", "api.luckyorange.com", "realtime.luckyorange.com", "cdn.luckyorange.com", "w1.luckyorange.com", "upload.luckyorange.net", "cs.luckyorange.net", "settings.luckyorange.net",
            "stats.wp.com",
            "notify.bugsnag.com", "sessions.bugsnag.com", "api.bugsnag.com", "app.bugsnag.com",
            "browser.sentry-cdn.com", "app.getsentry.com",
            "pixel.facebook.com", "an.facebook.com",
            "static.ads-twitter.com", "ads-api.twitter.com",
            "ads.linkedin.com", "analytics.pointdrive.linkedin.com",
            "ads.pinterest.com", "log.pinterest.com", "trk.pinterest.com",
            "events.reddit.com", "events.redditmedia.com",
            "ads.youtube.com",
            "ads-api.tiktok.com", "analytics.tiktok.com", "ads-sg.tiktok.com", "analytics-sg.tiktok.com", "business-api.tiktok.com", "ads.tiktok.com", "log.byteoversea.com",
            "ads.yahoo.com", "analytics.yahoo.com", "geo.yahoo.com", "udcm.yahoo.com", "analytics.query.yahoo.com", "partnerads.ysm.yahoo.com", "log.fc.yahoo.com", "gemini.yahoo.com", "adtech.yahooinc.com",
            "extmaps-api.yandex.net", "appmetrica.yandex.ru", "adfstat.yandex.ru", "metrika.yandex.ru", "offerwall.yandex.net", "adfox.yandex.ru",
            "auction.unityads.unity3d.com", "webview.unityads.unity3d.com", "config.unityads.unity3d.com", "adserver.unityads.unity3d.com",
            "iot-eu-logser.realme.com", "iot-logser.realme.com", "bdapi-ads.realmemobile.com", "bdapi-in-ads.realmemobile.com",
            "api.ad.xiaomi.com", "data.mistat.xiaomi.com", "data.mistat.india.xiaomi.com", "data.mistat.rus.xiaomi.com", "sdkconfig.ad.xiaomi.com", "sdkconfig.ad.intl.xiaomi.com", "tracking.rus.miui.com",
            "adsfs.oppomobile.com", "adx.ads.oppomobile.com", "ck.ads.oppomobile.com", "data.ads.oppomobile.com",
            "metrics.data.hicloud.com", "metrics2.data.hicloud.com", "grs.hicloud.com", "logservice.hicloud.com", "logservice1.hicloud.com", "logbak.hicloud.com",
            "click.oneplus.cn",
            "samsungads.com", "smetrics.samsung.com", "nmetrics.samsung.com", "samsung-com.112.2o7.net", "analytics-api.samsunghealthcn.com",
            "iadsdk.apple.com", "metrics.icloud.com", "metrics.mzstatic.com", "api-adservices.apple.com", "books-analytics-events.apple.com", "weather-analytics-events.apple.com", "notes-analytics-events.apple.com",
        ];
        let mut missed = Vec::new();
        for h in hosts {
            let url = format!("https://{}/fakepage.html", h);
            if !mgr.should_block(&url, "https://adblock.turtlecute.org/", "xmlhttprequest") {
                missed.push(h);
            }
        }
        println!("WINDOWS_TURTLECUTE_CHECK: blocked={}/{} missed={:?}", hosts.len() - missed.len(), hosts.len(), missed);
        assert!(missed.is_empty(), "Missed turtlecute hosts: {:?}", missed);
        assert!(mgr.should_block("https://adblock.turtlecute.org/js/widget/ads.js", "https://adblock.turtlecute.org/", "script"));
        assert!(mgr.should_block("https://adblock.turtlecute.org/js/pagead.js", "https://adblock.turtlecute.org/", "script"));
    }

    #[test]
    fn disabled_domain_lookup_is_case_insensitive_and_toggles_cleanly() {
        let mut initial = HashSet::new();
        initial.insert("example.com".to_string());
        let mgr = AdBlockManager::new_lazy(true, ListConfig::default(), initial, Vec::new());
        assert!(mgr.is_domain_disabled("example.com"));
        assert!(mgr.is_domain_disabled("EXAMPLE.COM"));
        assert!(!mgr.is_domain_disabled("other.com"));
        assert!(mgr.toggle_domain("Example.Com")); // now blocking again
        assert!(!mgr.is_domain_disabled("example.com"));
        assert!(!mgr.toggle_domain("OTHER.COM")); // now disabled
        assert!(mgr.is_domain_disabled("other.com"));
    }
}
