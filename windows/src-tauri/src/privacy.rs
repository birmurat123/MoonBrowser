use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;
use url::Url;

use crate::state::extract_host;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockCategory {
    Ad,
    Tracker,
    Fingerprinter,
    CookieBanner,
    Malware,
}

static TRACKING_PARAMS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut set = [
        "utm_source",
        "utm_medium",
        "utm_campaign",
        "utm_term",
        "utm_content",
        "utm_id",
        "utm_cid",
        "utm_reader",
        "utm_name",
        "utm_social",
        "utm_social-type",
        "utm_brand",
        "utm_pubreferrer",
        "utm_swu",
        "fbclid",
        "fb_action_ids",
        "fb_action_types",
        "fb_ref",
        "fb_source",
        "gclid",
        "gclsrc",
        "dclid",
        "gbraid",
        "wbraid",
        "msclkid",
        "yclid",
        "ymclid",
        "_openstat",
        "mc_eid",
        "mc_cid",
        "igshid",
        "igsh",
        "si",
        "spm",
        "vero_id",
        "vero_conv",
        "hsctatracking",
        "_hsenc",
        "_hsmi",
        "mkt_tok",
        "oly_enc_id",
        "oly_anon_id",
        "wickedid",
        "twclid",
        "ttclid",
        "li_fat_id",
        "epik",
        "s_kwcid",
        "pk_campaign",
        "pk_kwd",
        "pk_source",
        "pk_medium",
        "pk_content",
        "mtm_campaign",
        "mtm_source",
        "mtm_medium",
        "mtm_kwd",
        "mtm_content",
        "mtm_cid",
        "_ga",
        "_gl",
        "_ke",
        "hsa_acc",
        "hsa_cam",
        "hsa_grp",
        "hsa_ad",
        "hsa_src",
        "hsa_net",
        "hsa_ver",
        "hsa_la",
        "hsa_ol",
        "hsa_kw",
        "hsa_mt",
        "hsa_tgt",
        "rb_clickid",
        "s_cid",
        "icid",
        "ncid",
        "cmpid",
        "zanpid",
        "awc",
        "cjevent",
        "irclickid",
        "ref_src",
        "ref_url",
        "trk",
        "trkinfo",
        "scid",
        "guccounter",
        "guce_referrer",
        "guce_referrer_sig",
        "oft_id",
        "oft_k",
        "oft_lk",
        "oft_d",
        "oft_c",
        "oft_ck",
        "oft_ids",
        "oft_sk",
        "s_cid",
        "srsltid",
    ]
    .into_iter()
    .collect::<HashSet<&'static str>>();
    set.shrink_to_fit();
    set
});

static FINGERPRINTER_SIGNATURES: &[&str] = &[
    "fingerprintjs",
    "fpjs",
    "fpcdn.io",
    "fpnpmcdn.net",
    "clientjs",
    "evercookie",
    "device-fingerprint",
    "devicefingerprint",
    "iovation",
    "threatmetrix",
    "online-metrix.net",
    "h.online-metrix",
    "maxmind.com/js/device",
    "px-cdn.net",
    "perimeterx",
    "datadome",
    "distil",
    "siftscience.com",
    "cdn.sift.com",
    "castle.io",
    "arkoselabs",
    "forter.com",
    "kount.net",
    "bluecava.com",
    "tapad.com",
    "id5-sync.com",
    "criteo.com/js/ld",
    "rlcdn.com",
    "pippio.com",
    "liveramp.com",
];

static COOKIE_BANNER_SIGNATURES: &[&str] = &[
    "cookielaw.org",
    "onetrust.com",
    "cookiebot.com",
    "consent.cookiebot",
    "trustarc.com",
    "truste.com",
    "quantcast.mgr.consensu",
    "consensu.org",
    "didomi.io",
    "usercentrics.eu",
    "sourcepoint.mgr",
    "sp-prod.net",
    "privacy-mgmt.com",
    "osano.com",
    "termly.io",
    "iubenda.com",
    "cookieyes.com",
    "cookie-script.com",
    "civiccomputing.com",
    "fundingchoicesmessages.google.com",
    "consentmanager.net",
    "cmp.quantcast.com",
    "klaro",
    "cookieconsent",
    "cookie-banner",
    "gdpr",
];

static TRACKER_SIGNATURES: &[&str] = &[
    "google-analytics.com",
    "analytics.google.com",
    "googletagmanager.com",
    "stats.g.doubleclick.net",
    "connect.facebook.net",
    "pixel.facebook.com",
    "facebook.com/tr",
    "analytics.tiktok.com",
    "ads-twitter.com",
    "analytics.twitter.com",
    "t.co/i/adsct",
    "bat.bing.com",
    "clarity.ms",
    "hotjar.com",
    "hotjar.io",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "heap.io",
    "heapanalytics.com",
    "fullstory.com",
    "mouseflow.com",
    "crazyegg.com",
    "luckyorange.com",
    "inspectlet.com",
    "logrocket.com",
    "sentry.io",
    "bugsnag.com",
    "newrelic.com",
    "nr-data.net",
    "scorecardresearch.com",
    "quantserve.com",
    "chartbeat.com",
    "chartbeat.net",
    "parsely.com",
    "omtrdc.net",
    "2o7.net",
    "adobedtm.com",
    "demdex.net",
    "everesttech.net",
    "krxd.net",
    "bluekai.com",
    "exelator.com",
    "agkn.com",
    "mathtag.com",
    "adsymptotic.com",
    "bounceexchange.com",
    "hubspot.com",
    "hs-analytics.net",
    "hs-scripts.com",
    "marketo.net",
    "mktoresp.com",
    "pardot.com",
    "mc.yandex.ru",
    "yandex.ru/metrika",
    "matomo",
    "piwik",
    "snowplow",
    "braze.com",
    "branch.io",
    "adjust.com",
    "appsflyer.com",
    "kochava.com",
    "singular.net",
    "eulerian.net",
    "at-o.net",
    "tagcommander.com",
    "tracking",
    "telemetry",
    "beacon",
    "collect?",
    "/pixel",
    "/track",
    "/metrics",
];

pub static CNAME_CLOAKING_TARGETS: &[&str] = &[
    "eulerian.net",
    "omtrdc.net",
    "2o7.net",
    "adobedtm.com",
    "data.adobedc.net",
    "sc.omtrdc.net",
    "pardot.com",
    "dnsdelegation.io",
    "storetail.io",
    "keyade.com",
    "wizaly.com",
    "at-o.net",
    "tagcommander.com",
    "mktoresp.com",
    "actonsoftware.com",
    "eloqua.com",
    "branch.io",
    "bnc.lt",
    "criteo.com",
    "criteo.net",
    "sc-static.net",
    "intentmedia.net",
    "exacttarget.com",
    "hubspot.net",
    "hs-analytics.net",
    "adservice.google.com",
    "doubleclick.net",
    "google-analytics.com",
    "segment.io",
    "mixpanel.com",
    "amplitude.com",
    "plausible.io",
    "posthog.com",
    "fathomdns.com",
    "kameleoon.eu",
    "webtrekk.net",
    "wt-eu02.net",
    "commander1.com",
    "affex.org",
    "akstat.io",
    "go-mpulse.net",
    "optimizely.com",
    "abtasty.com",
    "ingenious.cloud",
    "btttag.com",
    "lytics.io",
    "tr.snapchat.com",
];

static SUSPICIOUS_CNAME_PREFIXES: &[&str] = &[
    "metrics.",
    "smetrics.",
    "om.",
    "omniture.",
    "track.",
    "trk.",
    "tracker.",
    "tracking.",
    "clk.",
    "click.",
    "eulerian.",
    "ea.",
    "analytics.",
    "collect.",
    "telemetry.",
    "tag.",
    "tags.",
    "sgtm.",
    "gtm.",
    "pixel.",
    "beacon.",
    "stats.",
    "stat.",
    "c.",
    "t.",
    "tr.",
    "fp.",
    "fpjs.",
];

static CNAME_CACHE: Lazy<RwLock<HashMap<String, Option<String>>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

/// Returns true if `host` is a suspicious first-party tracking subdomain whose CNAME should be
/// checked against known CNAME-cloaking tracker targets.
pub fn is_suspicious_cname_subdomain(host: &str, page_host: &str) -> bool {
    if host.is_empty() || page_host.is_empty() || host.eq_ignore_ascii_case(page_host) {
        return false;
    }
    if !is_same_site_hosts(host, page_host) {
        return false;
    }
    let hb = host.as_bytes();
    SUSPICIOUS_CNAME_PREFIXES.iter().any(|pref| {
        let pb = pref.as_bytes();
        hb.len() >= pb.len() && hb[..pb.len()].eq_ignore_ascii_case(pb)
    })
}

/// Checks cached CNAME result for a host. If unknown, schedules a non-blocking background DNS CNAME
/// resolution (via Windows `DnsQuery_W` when available) so page loads never stall on DNS!
/// Returns true if the host is already known to CNAME-cloak a tracker.
pub fn is_cname_cloaked_tracker(host: &str, page_host: &str) -> bool {
    if !is_suspicious_cname_subdomain(host, page_host) {
        return false;
    }
    let key = host.to_lowercase();
    if let Ok(cache) = CNAME_CACHE.read() {
        if let Some(target_opt) = cache.get(&key) {
            return target_opt.is_some();
        }
    }
    // Insert pending None immediately so we only resolve once per host, then probe in background
    if let Ok(mut cache) = CNAME_CACHE.write() {
        if cache.len() > 2000 {
            cache.clear();
            cache.shrink_to_fit();
        }
        if cache.contains_key(&key) {
            return cache.get(&key).and_then(|v| v.as_ref()).is_some();
        }
        cache.insert(key.clone(), None);
    }
    let host_bg = key.clone();
    std::thread::spawn(move || {
        if let Some(cname) = resolve_cname_windows(&host_bg) {
            let lower = cname.to_lowercase();
            let is_tracker = CNAME_CLOAKING_TARGETS.iter().any(|t| {
                lower == *t
                    || (lower.len() > t.len()
                        && lower.ends_with(*t)
                        && lower.as_bytes()[lower.len() - t.len() - 1] == b'.')
            });
            if is_tracker {
                if let Ok(mut cache) = CNAME_CACHE.write() {
                    cache.insert(host_bg, Some(lower));
                }
            }
        }
    });
    false
}

/// Lightweight CNAME lookup using nslookup-free Windows DnsQuery_W (loaded dynamically from dnsapi.dll
/// so we add zero link dependencies and zero overhead when idle).
#[cfg(windows)]
fn resolve_cname_windows(host: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_core::{w, PCSTR};

    #[repr(C)]
    struct DnsRecordA {
        p_next: *mut DnsRecordA,
        p_name: *mut u8,
        w_type: u16,
        w_data_length: u16,
        flags: u32,
        dw_ttl: u32,
        dw_reserved: u32,
        p_name_host: *mut u8, // DNS_PTR_DATAA for CNAME (type 5)
    }

    type DnsQueryAFn = unsafe extern "system" fn(
        *const u8,
        u16,
        u32,
        *mut c_void,
        *mut *mut DnsRecordA,
        *mut c_void,
    ) -> i32;
    type DnsRecordListFreeFn = unsafe extern "system" fn(*mut DnsRecordA, i32);

    const DNS_TYPE_CNAME: u16 = 0x0005;
    const DNS_QUERY_STANDARD: u32 = 0x0000_0000;

    unsafe {
        let hmod = LoadLibraryW(w!("dnsapi.dll")).ok()?;
        let q_ptr = GetProcAddress(hmod, PCSTR(b"DnsQuery_A\0".as_ptr()))?;
        let f_ptr = GetProcAddress(hmod, PCSTR(b"DnsRecordListFree\0".as_ptr()))?;
        let dns_query: DnsQueryAFn = std::mem::transmute(q_ptr);
        let dns_free: DnsRecordListFreeFn = std::mem::transmute(f_ptr);

        let mut c_host = host.as_bytes().to_vec();
        c_host.push(0);
        let mut rec_ptr: *mut DnsRecordA = std::ptr::null_mut();
        let status = dns_query(
            c_host.as_ptr(),
            DNS_TYPE_CNAME,
            DNS_QUERY_STANDARD,
            std::ptr::null_mut(),
            &mut rec_ptr,
            std::ptr::null_mut(),
        );
        if status != 0 || rec_ptr.is_null() {
            return None;
        }
        let mut found = None;
        let mut cur = rec_ptr;
        while !cur.is_null() {
            if (*cur).w_type == DNS_TYPE_CNAME && !(*cur).p_name_host.is_null() {
                if let Ok(s) = std::ffi::CStr::from_ptr((*cur).p_name_host as *const i8).to_str() {
                    found = Some(s.trim_end_matches('.').to_string());
                    break;
                }
            }
            cur = (*cur).p_next;
        }
        dns_free(rec_ptr, 1);
        found
    }
}

#[cfg(not(windows))]
fn resolve_cname_windows(_host: &str) -> Option<String> {
    None
}

/// Classify a blocked request into Ad / Tracker / Fingerprinter / CookieBanner / Malware
/// with zero extra RAM (lightweight domain/path heuristics on already-blocked URLs).
pub fn classify_blocked_request(request_url: &str, is_malware_match: bool) -> BlockCategory {
    if is_malware_match {
        return BlockCategory::Malware;
    }
    let lower = request_url.to_lowercase();
    if FINGERPRINTER_SIGNATURES.iter().any(|s| lower.contains(s)) {
        return BlockCategory::Fingerprinter;
    }
    if COOKIE_BANNER_SIGNATURES.iter().any(|s| lower.contains(s)) {
        return BlockCategory::CookieBanner;
    }
    if TRACKER_SIGNATURES.iter().any(|s| lower.contains(s)) {
        return BlockCategory::Tracker;
    }
    BlockCategory::Ad
}

/// Strip known tracking query parameters (`utm_*`, `fbclid`, `gclid`, `msclkid`, `si`, etc.)
/// while keeping OAuth / sign-in / legitimate functionality intact.
pub fn strip_tracking_params(raw_url: &str) -> (String, usize) {
    let Ok(mut parsed) = Url::parse(raw_url) else {
        return (raw_url.to_string(), 0);
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return (raw_url.to_string(), 0);
    }
    if parsed.query().is_none() {
        return (raw_url.to_string(), 0);
    }

    // Never touch query parameters on OAuth / SSO / authentication endpoints
    let host_l = parsed.host_str().unwrap_or("").to_lowercase();
    let path_l = parsed.path().to_lowercase();
    if host_l.starts_with("accounts.")
        || host_l.starts_with("login.")
        || host_l.starts_with("auth.")
        || host_l.starts_with("oauth.")
        || host_l.starts_with("sso.")
        || path_l.contains("/oauth")
        || path_l.contains("/signin")
        || path_l.contains("/login")
        || path_l.contains("/auth/")
    {
        return (raw_url.to_string(), 0);
    }

    let is_tracking_key = |k: &str| -> bool {
        if k.bytes().all(|b| !b.is_ascii_uppercase()) {
            TRACKING_PARAMS.contains(k)
                || k.starts_with("utm_")
                || k.starts_with("hsa_")
                || k.starts_with("pk_")
                || k.starts_with("mtm_")
        } else {
            let kl = k.to_ascii_lowercase();
            TRACKING_PARAMS.contains(kl.as_str())
                || kl.starts_with("utm_")
                || kl.starts_with("hsa_")
                || kl.starts_with("pk_")
                || kl.starts_with("mtm_")
        }
    };

    // Fast path: avoid allocating Vec<(String, String)> when no tracking params are present
    if !parsed.query_pairs().any(|(k, _)| is_tracking_key(&k)) {
        return (raw_url.to_string(), 0);
    }

    let mut kept: Vec<(String, String)> = Vec::new();
    let mut removed = 0usize;
    for (k, v) in parsed.query_pairs() {
        if is_tracking_key(&k) {
            removed += 1;
        } else {
            kept.push((k.into_owned(), v.into_owned()));
        }
    }

    if kept.is_empty() {
        parsed.set_query(None);
    } else {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in kept {
            ser.append_pair(&k, &v);
        }
        parsed.set_query(Some(&ser.finish()));
    }
    (parsed.to_string(), removed)
}

/// Unwrap known link-click / bounce tracking redirect URLs (Google `/url?q=`, Facebook `l.facebook.com`,
/// YouTube `/redirect?q=`, Instagram `l.instagram.com`, Reddit `out.reddit.com`, Outlook SafeLinks,
/// Slack `slack-redir.net`, Steam linkfilter, VK away.php).
pub fn unwrap_redirect_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    let path = parsed.path().to_lowercase();

    let extract_param = |keys: &[&str]| -> Option<String> {
        for (k, v) in parsed.query_pairs() {
            if keys.iter().any(|target| k.eq_ignore_ascii_case(target)) {
                let candidate = v.trim();
                if candidate.starts_with("https://") || candidate.starts_with("http://") {
                    return Some(candidate.to_string());
                }
            }
        }
        None
    };

    // Google outbound redirect: https://www.google.com/url?q=https://...
    if (host.contains(".google.") || host.starts_with("google.")) && path == "/url" {
        return extract_param(&["q", "url"]);
    }
    // Facebook / Messenger / Instagram link shims
    if host == "l.facebook.com"
        || host == "lm.facebook.com"
        || host == "l.messenger.com"
        || host == "l.instagram.com"
    {
        return extract_param(&["u"]);
    }
    // YouTube outbound redirect
    if (host == "www.youtube.com" || host == "youtube.com" || host == "m.youtube.com")
        && path == "/redirect"
    {
        return extract_param(&["q"]);
    }
    // Reddit outbound bounce
    if host == "out.reddit.com" {
        return extract_param(&["url"]);
    }
    // Microsoft Outlook SafeLinks
    if host.ends_with(".safelinks.protection.outlook.com") {
        return extract_param(&["url"]);
    }
    // Slack redirect
    if host == "slack-redir.net" && path == "/link" {
        return extract_param(&["url"]);
    }
    // Steam linkfilter
    if host == "steamcommunity.com" && path.starts_with("/linkfilter") {
        return extract_param(&["u", "url"]);
    }
    // VK outbound
    if host == "vk.com" && path == "/away.php" {
        return extract_param(&["to"]);
    }

    None
}

/// Rewrite Google AMP viewer / AMP CDN URLs to their canonical non-AMP URLs.
pub fn rewrite_amp_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    let path = parsed.path();

    // 1. https://www.google.com/amp/s/example.com/article -> https://example.com/article
    if (host.contains(".google.") || host.starts_with("google.")) && path.starts_with("/amp/") {
        let rest = &path["/amp/".len()..];
        if let Some(after_s) = rest.strip_prefix("s/") {
            let mut target = format!("https://{}", after_s);
            if let Some(q) = parsed.query() {
                target.push('?');
                target.push_str(q);
            }
            if Url::parse(&target).is_ok() {
                return Some(target);
            }
        } else if !rest.is_empty() && rest.contains('.') {
            let target = format!("https://{}", rest);
            if Url::parse(&target).is_ok() {
                return Some(target);
            }
        }
    }

    // 2. https://example-com.cdn.ampproject.org/c/s/example.com/article -> https://example.com/article
    if host.ends_with(".cdn.ampproject.org") {
        for prefix in ["/c/s/", "/v/s/", "/c/", "/v/"] {
            if let Some(after) = path.strip_prefix(prefix) {
                let target = format!("https://{}", after);
                if Url::parse(&target).is_ok() {
                    return Some(target);
                }
            }
        }
    }

    None
}

/// Apply full URL privacy sanitization (redirect unwrap -> AMP canonical rewrite -> tracking param strip).
/// Returns `(cleaned_url, did_change)`.
pub fn sanitize_navigation_url(raw_url: &str, strip_params: bool, redirect_amp: bool) -> (String, bool) {
    let mut current = raw_url.to_string();
    let mut changed = false;

    if let Some(unwrapped) = unwrap_redirect_url(&current) {
        current = unwrapped;
        changed = true;
    }
    if redirect_amp {
        if let Some(canonical) = rewrite_amp_url(&current) {
            current = canonical;
            changed = true;
        }
    }
    if strip_params {
        let (stripped, count) = strip_tracking_params(&current);
        if count > 0 {
            current = stripped;
            changed = true;
        }
    }
    (current, changed)
}

/// Implement `strict-origin-when-cross-origin` referrer trimming.
/// Returns `Some(trimmed_referer)` if the header should be rewritten (or empty string to remove on HTTPS->HTTP downgrade).
pub fn trim_cross_origin_referer(referer: &str, request_url: &str) -> Option<String> {
    let ref_u = Url::parse(referer).ok()?;
    let req_u = Url::parse(request_url).ok()?;

    // Downgrade HTTPS -> HTTP: drop referrer completely
    if ref_u.scheme() == "https" && req_u.scheme() == "http" {
        return Some(String::new());
    }

    // Same origin: keep as-is
    if ref_u.origin() == req_u.origin() {
        return None;
    }

    // Cross-origin: trim to origin + "/" only
    let origin = format!("{}/", ref_u.origin().ascii_serialization());
    if origin != referer {
        Some(origin)
    } else {
        None
    }
}

fn strip_www_ascii(host: &str) -> &str {
    let b = host.as_bytes();
    if b.len() > 4 && b[..4].eq_ignore_ascii_case(b"www.") {
        &host[4..]
    } else {
        host
    }
}

fn etld_plus_one(host: &str) -> Option<&str> {
    let h = strip_www_ascii(host).trim_end_matches('.');
    let last_dot = h.rfind('.')?;
    let tld = &h[last_dot + 1..];
    if tld.is_empty() {
        return None;
    }
    let prefix = &h[..last_dot];
    if let Some(prev_dot) = prefix.rfind('.') {
        let sld = &prefix[prev_dot + 1..];
        if tld.len() == 2
            && (sld.eq_ignore_ascii_case("co")
                || sld.eq_ignore_ascii_case("com")
                || sld.eq_ignore_ascii_case("org")
                || sld.eq_ignore_ascii_case("net")
                || sld.eq_ignore_ascii_case("ac")
                || sld.eq_ignore_ascii_case("gov")
                || sld.eq_ignore_ascii_case("edu"))
        {
            let before_sld = &prefix[..prev_dot];
            let start = before_sld.rfind('.').map(|i| i + 1).unwrap_or(0);
            return Some(&h[start..]);
        }
        return Some(&h[prev_dot + 1..]);
    }
    Some(h)
}

pub fn is_same_site_hosts(a: &str, b: &str) -> bool {
    let a = strip_www_ascii(a);
    let b = strip_www_ascii(b);
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    match (etld_plus_one(a), etld_plus_one(b)) {
        (Some(ea), Some(eb)) => ea.eq_ignore_ascii_case(eb),
        _ => false,
    }
}

pub fn is_third_party_request(req_url: &str, source_url: &str) -> bool {
    let Some(rh) = extract_host(req_url) else {
        return false;
    };
    let Some(sh) = extract_host(source_url) else {
        return false;
    };
    !is_same_site_hosts(&rh, &sh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tracking_params_and_preserves_legit_params() {
        let (clean, n) = strip_tracking_params(
            "https://example.com/article?id=42&utm_source=twitter&fbclid=abc123&gclid=xyz&si=999",
        );
        assert_eq!(n, 4);
        assert_eq!(clean, "https://example.com/article?id=42");

        // All params removed -> no trailing '?'
        let (clean2, n2) = strip_tracking_params("https://youtu.be/dQw4w9WgXcQ?si=abcdef123");
        assert_eq!(n2, 1);
        assert_eq!(clean2, "https://youtu.be/dQw4w9WgXcQ");

        // OAuth / login URLs are left untouched
        let oauth = "https://accounts.google.com/o/oauth2/auth?client_id=1&si=keep";
        let (clean3, n3) = strip_tracking_params(oauth);
        assert_eq!(n3, 0);
        assert_eq!(clean3, oauth);
    }

    #[test]
    fn unwraps_redirect_and_amp_urls() {
        assert_eq!(
            unwrap_redirect_url("https://www.google.com/url?q=https%3A%2F%2Fen.wikipedia.org%2Fwiki%2FMoon&sa=U"),
            Some("https://en.wikipedia.org/wiki/Moon".to_string())
        );
        assert_eq!(
            unwrap_redirect_url("https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.com%2Fpost%3Futm_source%3Dfb"),
            Some("https://example.com/post?utm_source=fb".to_string())
        );
        assert_eq!(
            rewrite_amp_url("https://www.google.com/amp/s/www.bbc.com/news/world-123"),
            Some("https://www.bbc.com/news/world-123".to_string())
        );
        assert_eq!(
            rewrite_amp_url("https://www-bbc-com.cdn.ampproject.org/c/s/www.bbc.com/news/world-123"),
            Some("https://www.bbc.com/news/world-123".to_string())
        );

        // Chained sanitize: unwrap + strip tracking params
        let (final_url, changed) = sanitize_navigation_url(
            "https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.com%2Fpost%3Ffbclid%3D12345%26page%3D2",
            true,
            true,
        );
        assert!(changed);
        assert_eq!(final_url, "https://example.com/post?page=2");
    }

    #[test]
    fn trims_cross_origin_referrers() {
        assert_eq!(
            trim_cross_origin_referer("https://news.example.com/secret/article?a=1", "https://cdn.other.org/img.png"),
            Some("https://news.example.com/".to_string())
        );
        assert_eq!(
            trim_cross_origin_referer("https://news.example.com/a", "http://insecure.other.org/b"),
            Some(String::new())
        );
        assert_eq!(
            trim_cross_origin_referer("https://news.example.com/a", "https://news.example.com/b"),
            None
        );
    }

    #[test]
    fn classifies_blocked_categories() {
        assert_eq!(
            classify_blocked_request("https://fpcdn.io/v3/fp.js", false),
            BlockCategory::Fingerprinter
        );
        assert_eq!(
            classify_blocked_request("https://cdn.cookielaw.org/scripttemplates/otSDKStub.js", false),
            BlockCategory::CookieBanner
        );
        assert_eq!(
            classify_blocked_request("https://www.google-analytics.com/g/collect", false),
            BlockCategory::Tracker
        );
        assert_eq!(
            classify_blocked_request("https://doubleclick.net/ad.js", false),
            BlockCategory::Ad
        );
    }

    #[test]
    fn same_site_and_cname_checks_are_zero_alloc_and_case_insensitive() {
        assert!(is_same_site_hosts("WWW.Example.COM", "api.example.com"));
        assert!(is_same_site_hosts("shop.bbc.co.uk", "news.bbc.co.uk"));
        assert!(!is_same_site_hosts("bbc.co.uk", "other.co.uk"));
        assert!(!is_same_site_hosts("localhost", "example.com"));

        assert!(is_suspicious_cname_subdomain("Metrics.Example.com", "www.example.com"));
        assert!(!is_suspicious_cname_subdomain("example.com", "example.com"));
        assert!(!is_suspicious_cname_subdomain("metrics.other.com", "example.com"));
    }

    #[test]
    fn tracking_param_fast_path_preserves_oauth_and_video_urls() {
        let yt = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s";
        let (clean, n) = strip_tracking_params(yt);
        assert_eq!(n, 0);
        assert_eq!(clean, yt);

        let oauth = "https://accounts.example.com/oauth/authorize?client_id=1&utm_source=keep";
        let (clean_oauth, n_oauth) = strip_tracking_params(oauth);
        assert_eq!(n_oauth, 0);
        assert_eq!(clean_oauth, oauth);

        let dirty = "https://news.example.com/article?id=99&UTM_SOURCE=mail&fbclid=abc123";
        let (clean_dirty, n_dirty) = strip_tracking_params(dirty);
        assert_eq!(n_dirty, 2);
        assert_eq!(clean_dirty, "https://news.example.com/article?id=99");
    }
}
