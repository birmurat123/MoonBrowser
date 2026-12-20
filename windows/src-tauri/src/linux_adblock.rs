//! Native Linux WebKitGTK UserContentFilterStore ad & tracker blocker.
//!
//! Compiles the exact same filter lists as Windows (`adblock_engine::LIST_SOURCES` + starter rules)
//! into WebKit Content Blocker JSON chunks via `adblock::content_blocking`, compiles them once with
//! `WebKitUserContentFilterStore` into memory-mapped binary DFAs on disk, and loads them in ~10 ms
//! on subsequent startups with minimal RAM and 0% idle CPU.

use adblock::content_blocking::{
    ignore_previous_fp_documents, CbAction, CbLoadType, CbResourceType, CbRule,
    CbRuleCreationFailure, CbRuleEquivalent, CbTrigger, CbType,
};
use adblock::filters::network::NetworkFilterMask;
use adblock::lists::{parse_filter, ParseOptions, ParsedLine};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::AppHandle;
use webkit2gtk::ffi;
use webkit2gtk::gio;
use webkit2gtk::glib;
use webkit2gtk::glib::translate::{FromGlibPtrFull, ToGlibPtr};
use webkit2gtk::{
    UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserStyleLevel,
    UserStyleSheet,
};

use crate::adblock_engine::{raw_starter_rules, ListConfig, ListKind, LIST_SOURCES};
use crate::state::data_dir;
use crate::SharedState;

const CACHE_VERSION: &str = "v2";
const MAX_BLOCK_RULES_PER_CHUNK: usize = 30_000;
const MAX_COSMETIC_RULES_PER_CHUNK: usize = 15_000;
const MIN_BISECT_CHUNK: usize = 250;

/// Linux-only supplementary starter rules covering first-party ad scripts, OEM telemetry,
/// analytics, error-monitoring, social trackers, and ad networks so protection is complete
/// immediately on first launch (even before the 14 upstream lists finish downloading) and
/// covers mobile/OEM telemetry hosts not listed in desktop-only EasyList.
const LINUX_SUPPLEMENT_RULES: &str = r#"
! First-party ad script tests & common ad scripts
/js/widget/ads.js
/js/pagead.js
/ads.js$script
/pagead.js$script
||steadfastsystem.com^
! Ads (Amazon, Google, DoubleClick, AdColony, Media.net)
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
! Analytics & Session Recording
||click.googleanalytics.com^
||adm.hotjar.com^
||identify.hotjar.com^
||insights.hotjar.com^
||script.hotjar.com^
||surveys.hotjar.com^
||careers.hotjar.com^
||cdn.mouseflow.com^
||o2.mouseflow.com^
||gtm.mouseflow.com^
||api.mouseflow.com^
||tools.mouseflow.com^
||cdn-test.mouseflow.com^
||freshmarketer.com^
||claritybt.freshmarketer.com^
||fwtracks.freshmarketer.com^
||api.luckyorange.com^
||realtime.luckyorange.com^
||cdn.luckyorange.com^
||w1.luckyorange.com^
||upload.luckyorange.net^
||cs.luckyorange.net^
||settings.luckyorange.net^
||stats.wp.com^
! Error & Crash Trackers
||notify.bugsnag.com^
||sessions.bugsnag.com^
||api.bugsnag.com^
||app.bugsnag.com^
||app.getsentry.com^
! Social Trackers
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
! Mixed Ad & Tracking Networks (Yahoo, Yandex, Unity)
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
! Device Maker / OEM Telemetry (Realme, Xiaomi, Oppo, Huawei, OnePlus, Samsung, Apple)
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
||samsung-com.112.2o7.net^
||analytics-api.samsunghealthcn.com^
||iadsdk.apple.com^
||metrics.icloud.com^
||metrics.mzstatic.com^
||api-adservices.apple.com^
||books-analytics-events.apple.com^
||weather-analytics-events.apple.com^
||notes-analytics-events.apple.com^
"#;

/// Compact generic cosmetic CSS applied natively via WebKit `UserStyleSheet` (0% idle CPU,
/// pre-paint, covers both static and dynamically-injected ad elements and cookie banners).
pub fn build_generic_cosmetic_stylesheet(cookie_banners: bool) -> UserStyleSheet {
    let mut css = String::from(
        ".ad-banner, .ad-slot, .ad-container, .adsbox, .adsbygoogle, .sponsored-ad, \
         .promo-banner-ad, .banner-ads, .banner_ads, .ad-unit, .afs_ads, .ad-zone, \
         .ad-space, .textads, .an-sponsored, #ad-banner, #ad-container, #google_ads_iframe, \
         #interads, #adsense, [data-ad-slot], [data-testid=\"ad-banner\"], \
         ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, \
         ytd-promoted-sparkles-web-renderer, #player-ads, #masthead-ad \
         { display: none !important; }\n",
    );
    if cookie_banners {
        css.push_str(
            "#onetrust-banner-sdk, #onetrust-consent-sdk, #CybotCookiebotDialog, \
             #CybotCookiebotDialogBodyUnderlay, #didomi-host, #qc-cmp2-container, \
             .osano-cm-window, #truste-consent-track, .fc-consent-root, \
             #cookie-banner, #cookie-consent, #cookie-notice, \
             .cookie-banner, .cookie-consent-banner, .cc-window, \
             [data-testid=\"cookie-banner\"] \
             { display: none !important; }\n",
        );
    }
    UserStyleSheet::new(
        &css,
        UserContentInjectedFrames::AllFrames,
        UserStyleLevel::User,
        &[],
        &[],
    )
}

/// RAII wrapper around `WebKitUserContentFilter` (main-thread only).
pub struct ContentFilterHandle {
    ptr: *mut ffi::WebKitUserContentFilter,
}

impl ContentFilterHandle {
    unsafe fn from_full(ptr: *mut ffi::WebKitUserContentFilter) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            Some(Self { ptr })
        }
    }

    pub fn as_ptr(&self) -> *mut ffi::WebKitUserContentFilter {
        self.ptr
    }
}

impl Clone for ContentFilterHandle {
    fn clone(&self) -> Self {
        unsafe {
            ffi::webkit_user_content_filter_ref(self.ptr);
        }
        Self { ptr: self.ptr }
    }
}

impl Drop for ContentFilterHandle {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ffi::webkit_user_content_filter_unref(self.ptr);
            }
        }
    }
}

/// RAII wrapper around `WebKitUserContentFilterStore` (main-thread only).
pub struct FilterStoreHandle {
    ptr: *mut ffi::WebKitUserContentFilterStore,
}

impl FilterStoreHandle {
    pub fn new(storage_dir: &Path) -> Option<Self> {
        let _ = fs::create_dir_all(storage_dir);
        let c_path = CString::new(storage_dir.to_string_lossy().as_bytes()).ok()?;
        let ptr = unsafe { ffi::webkit_user_content_filter_store_new(c_path.as_ptr()) };
        if ptr.is_null() {
            None
        } else {
            Some(Self { ptr })
        }
    }

    fn as_ptr(&self) -> *mut ffi::WebKitUserContentFilterStore {
        self.ptr
    }
}

impl Clone for FilterStoreHandle {
    fn clone(&self) -> Self {
        unsafe {
            glib::gobject_ffi::g_object_ref(self.ptr as *mut _);
        }
        Self { ptr: self.ptr }
    }
}

impl Drop for FilterStoreHandle {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                glib::gobject_ffi::g_object_unref(self.ptr as *mut _);
            }
        }
    }
}

pub fn attach_filters_to_ucm(
    ucm: &UserContentManager,
    active: bool,
    filters: &[ContentFilterHandle],
    style_sheet: Option<&UserStyleSheet>,
) {
    let ucm_ptr: *mut ffi::WebKitUserContentManager = ucm.to_glib_none().0;
    unsafe {
        ffi::webkit_user_content_manager_remove_all_filters(ucm_ptr);
    }
    ucm.remove_all_style_sheets();
    if !active {
        return;
    }
    for f in filters {
        unsafe {
            ffi::webkit_user_content_manager_add_filter(ucm_ptr, f.as_ptr());
        }
    }
    if let Some(ss) = style_sheet {
        ucm.add_style_sheet(ss);
    }
}

/// Async FFI wrapper around `webkit_user_content_filter_store_load`.
fn store_load_async<F>(store: &FilterStoreHandle, identifier: &str, cb: F)
where
    F: FnOnce(Result<ContentFilterHandle, String>) + 'static,
{
    let Ok(c_id) = CString::new(identifier) else {
        cb(Err("invalid filter id".to_string()));
        return;
    };
    struct State {
        store: FilterStoreHandle,
        cb: Option<Box<dyn FnOnce(Result<ContentFilterHandle, String>)>>,
    }
    unsafe extern "C" fn on_done(
        _source: *mut glib::gobject_ffi::GObject,
        res: *mut gio::ffi::GAsyncResult,
        user_data: glib::ffi::gpointer,
    ) {
        let mut st = Box::from_raw(user_data as *mut State);
        let mut err: *mut glib::ffi::GError = ptr::null_mut();
        let f_ptr =
            ffi::webkit_user_content_filter_store_load_finish(st.store.as_ptr(), res, &mut err);
        let out = if !err.is_null() {
            let gerr = glib::Error::from_glib_full(err);
            Err(gerr.message().to_string())
        } else if let Some(h) = ContentFilterHandle::from_full(f_ptr) {
            Ok(h)
        } else {
            Err("null filter returned from load".to_string())
        };
        if let Some(cb) = st.cb.take() {
            cb(out);
        }
    }
    let state = Box::new(State {
        store: store.clone(),
        cb: Some(Box::new(cb)),
    });
    unsafe {
        ffi::webkit_user_content_filter_store_load(
            store.as_ptr(),
            c_id.as_ptr(),
            ptr::null_mut(),
            Some(on_done),
            Box::into_raw(state) as glib::ffi::gpointer,
        );
    }
}

/// Async FFI wrapper around `webkit_user_content_filter_store_save`.
fn store_save_async<F>(store: &FilterStoreHandle, identifier: &str, json_bytes: &[u8], cb: F)
where
    F: FnOnce(Result<ContentFilterHandle, String>) + 'static,
{
    let Ok(c_id) = CString::new(identifier) else {
        cb(Err("invalid filter id".to_string()));
        return;
    };
    let gbytes = glib::Bytes::from(json_bytes);
    struct State {
        store: FilterStoreHandle,
        _bytes: glib::Bytes,
        cb: Option<Box<dyn FnOnce(Result<ContentFilterHandle, String>)>>,
    }
    unsafe extern "C" fn on_done(
        _source: *mut glib::gobject_ffi::GObject,
        res: *mut gio::ffi::GAsyncResult,
        user_data: glib::ffi::gpointer,
    ) {
        let mut st = Box::from_raw(user_data as *mut State);
        let mut err: *mut glib::ffi::GError = ptr::null_mut();
        let f_ptr =
            ffi::webkit_user_content_filter_store_save_finish(st.store.as_ptr(), res, &mut err);
        let out = if !err.is_null() {
            let gerr = glib::Error::from_glib_full(err);
            Err(gerr.message().to_string())
        } else if let Some(h) = ContentFilterHandle::from_full(f_ptr) {
            Ok(h)
        } else {
            Err("null filter returned from save".to_string())
        };
        if let Some(cb) = st.cb.take() {
            cb(out);
        }
    }
    let raw_bytes = gbytes.to_glib_none().0;
    let state = Box::new(State {
        store: store.clone(),
        _bytes: gbytes,
        cb: Some(Box::new(cb)),
    });
    unsafe {
        ffi::webkit_user_content_filter_store_save(
            store.as_ptr(),
            c_id.as_ptr(),
            raw_bytes,
            ptr::null_mut(),
            Some(on_done),
            Box::into_raw(state) as glib::ffi::gpointer,
        );
    }
}

/// Async FFI wrapper around `webkit_user_content_filter_store_remove` (cleanup stale IDs).
fn store_remove_async(store: &FilterStoreHandle, identifier: &str) {
    let Ok(c_id) = CString::new(identifier) else {
        return;
    };
    unsafe extern "C" fn on_done(
        source: *mut glib::gobject_ffi::GObject,
        res: *mut gio::ffi::GAsyncResult,
        _user_data: glib::ffi::gpointer,
    ) {
        let mut err: *mut glib::ffi::GError = ptr::null_mut();
        let _ = ffi::webkit_user_content_filter_store_remove_finish(
            source as *mut ffi::WebKitUserContentFilterStore,
            res,
            &mut err,
        );
        if !err.is_null() {
            let _ = glib::Error::from_glib_full(err);
        }
    }
    unsafe {
        ffi::webkit_user_content_filter_store_remove(
            store.as_ptr(),
            c_id.as_ptr(),
            ptr::null_mut(),
            Some(on_done),
            ptr::null_mut(),
        );
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FilterCacheManifest {
    fingerprint: String,
    filter_ids: Vec<String>,
    total_cb_rules: usize,
}

fn filters_store_dir() -> PathBuf {
    data_dir().join("webkit-filters")
}

fn manifest_path() -> PathBuf {
    filters_store_dir().join("manifest.json")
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

pub fn compute_webkit_filter_fingerprint(cfg: ListConfig) -> String {
    let dir = lists_dir();
    let last_updated = fs::read_to_string(dir.join("last_updated.txt"))
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    let mut fp = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        CACHE_VERSION,
        cfg.annoyances as u8,
        cfg.easyprivacy as u8,
        cfg.privacy_and_malware as u8,
        cfg.cookie_banners as u8,
        last_updated,
        raw_starter_rules().len(),
        LINUX_SUPPLEMENT_RULES.len(),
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
    fp
}

fn short_hash(s: &str) -> String {
    // Stable FNV-1a 64-bit hex digest for filter IDs
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

fn is_valid_webkit_regex(pat: &str) -> bool {
    if pat.is_empty() || pat.len() > 256 || !pat.is_ascii() {
        return false;
    }
    let bytes = pat.as_bytes();
    let mut i = 0;
    let mut paren_depth: i32 = 0;
    let mut in_bracket = false;
    let mut bracket_start = 0usize;
    let mut prev_escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x20 || b == 0x7f {
            return false;
        }
        if prev_escaped {
            // Disallow backreferences (\1..\9) and unsupported escapes (\b, \B, \p, \P, \k, \u, \x)
            if matches!(
                b,
                b'1'..=b'9' | b'b' | b'B' | b'p' | b'P' | b'k' | b'u' | b'x' | b'd' | b'D' | b'w' | b'W' | b's' | b'S'
            ) {
                return false;
            }
            prev_escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' {
            prev_escaped = true;
            i += 1;
            continue;
        }
        if in_bracket {
            if b == b']' && i > bracket_start {
                in_bracket = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'[' => {
                in_bracket = true;
                bracket_start = i + 1;
                if bracket_start < bytes.len() && bytes[bracket_start] == b'^' {
                    bracket_start += 1;
                }
            }
            b']' => return false,
            b'(' => {
                // Disallow lookahead / non-capturing / named groups (?...)
                if i + 1 < bytes.len() && bytes[i + 1] == b'?' {
                    return false;
                }
                if i + 1 < bytes.len() && bytes[i + 1] == b')' {
                    return false;
                }
                paren_depth += 1;
            }
            b')' => {
                paren_depth -= 1;
                if paren_depth < 0 {
                    return false;
                }
            }
            b'{' | b'}' => return false,
            _ => {}
        }
        i += 1;
    }
    if prev_escaped || in_bracket || paren_depth != 0 {
        return false;
    }
    // Validate simple character class ranges like [z-a]
    let mut j = 0;
    while j < bytes.len() {
        if bytes[j] == b'\\' {
            j += 2;
            continue;
        }
        if bytes[j] == b'[' {
            j += 1;
            if j < bytes.len() && bytes[j] == b'^' {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && bytes[j] != b']' {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'-' && j > start && j + 1 < bytes.len() && bytes[j + 1] != b']' {
                    let lo = bytes[j - 1];
                    let hi = bytes[j + 1];
                    if lo > hi {
                        return false;
                    }
                }
                j += 1;
            }
        }
        j += 1;
    }
    true
}

fn is_valid_webkit_domain(dom: &str) -> bool {
    if dom.is_empty() || dom.len() > 253 || !dom.is_ascii() {
        return false;
    }
    let clean = dom.strip_prefix('*').unwrap_or(dom);
    if clean.is_empty() || clean == "." || clean.starts_with('.') || clean.ends_with('.') {
        return false;
    }
    if !clean.contains('.') {
        return false;
    }
    clean
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
}

fn is_valid_webkit_css_selector(sel: &str) -> bool {
    let s = sel.trim();
    if s.is_empty() || s.len() > 240 || !s.is_ascii() {
        return false;
    }
    for bad in [
        ":has(",
        ":style(",
        ":has-text(",
        ":-abp-",
        ":upward(",
        ":xpath(",
        ":matches-css(",
        ":remove(",
        ":min-text-length(",
        ":watch-attr(",
        ":others(",
        ":matches-attr(",
        ":matches-path(",
        ":matches-prop(",
        "\\:",
        "</style",
        "{",
        "}",
        ";",
    ] {
        if s.contains(bad) {
            return false;
        }
    }
    let mut sq = 0i32;
    let mut par = 0i32;
    let mut in_dq = false;
    let mut in_sq = false;
    for ch in s.chars() {
        if in_dq {
            if ch == '"' {
                in_dq = false;
            }
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            continue;
        }
        match ch {
            '"' => in_dq = true,
            '\'' => in_sq = true,
            '[' => sq += 1,
            ']' => {
                sq -= 1;
                if sq < 0 {
                    return false;
                }
            }
            '(' => par += 1,
            ')' => {
                par -= 1;
                if par < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    !in_dq && !in_sq && sq == 0 && par == 0
}

fn sanitize_cb_rule(mut rule: CbRule) -> Option<CbRule> {
    if !is_valid_webkit_regex(&rule.trigger.url_filter) {
        return None;
    }
    if let Some(ref mut doms) = rule.trigger.if_domain {
        doms.retain(|d| is_valid_webkit_domain(d));
        if doms.is_empty() || doms.len() > 100 {
            return None;
        }
    }
    if let Some(ref mut doms) = rule.trigger.unless_domain {
        doms.retain(|d| is_valid_webkit_domain(d));
        if doms.is_empty() || doms.len() > 100 {
            return None;
        }
    }
    if rule.trigger.if_domain.is_some() && rule.trigger.unless_domain.is_some() {
        return None;
    }
    // Never allow a blanket ".*" or "^https?://" block rule with no domain restriction
    if rule.action.typ == CbType::Block
        && matches!(
            rule.trigger.url_filter.as_str(),
            ".*" | "^https?://" | "^http://" | "^https://" | "^wss?://"
        )
        && rule.trigger.if_domain.is_none()
    {
        return None;
    }
    Some(rule)
}

/// Convert a single network line whose only resource types were `$websocket`/`$ping`/`$other`
/// into a WebKit `raw` CbRule so WebSockets, pings, and worker fetches are covered too.
fn try_convert_raw_fallback(line: &str) -> Option<Vec<CbRule>> {
    let dollar = line.rfind('$')?;
    let pattern = &line[..dollar];
    let opts = &line[dollar + 1..];
    let mut new_opts = Vec::new();
    let mut replaced = false;
    for opt in opts.split(',') {
        let t = opt.trim();
        if matches!(t, "websocket" | "ping" | "other") {
            if !replaced {
                new_opts.push("xmlhttprequest");
                replaced = true;
            }
        } else if !t.is_empty() {
            new_opts.push(t);
        }
    }
    if !replaced {
        return None;
    }
    let rewritten = format!("{}${}", pattern, new_opts.join(","));
    match parse_filter(&rewritten, true, ParseOptions::default()) {
        Ok(ParsedLine::Network(nf)) => match CbRuleEquivalent::try_from(nf) {
            Ok(equiv) => {
                let mut out = Vec::new();
                for r in equiv {
                    if let Some(clean) = sanitize_cb_rule(r) {
                        out.push(clean);
                    }
                }
                if out.is_empty() {
                    None
                } else {
                    Some(out)
                }
            }
            Err(_) => None,
        },
        _ => None,
    }
}

fn cb_rule_dedup_key(r: &CbRule) -> String {
    let mut s = String::with_capacity(r.trigger.url_filter.len() + 24);
    s.push(match r.action.typ {
        CbType::Block => 'B',
        CbType::IgnorePreviousRules => 'E',
        CbType::CssDisplayNone => 'C',
        CbType::BlockCookies => 'K',
        CbType::MakeHttps => 'H',
    });
    s.push('|');
    s.push_str(&r.trigger.url_filter);
    if let Some(ref rt) = r.trigger.resource_type {
        let mut names: Vec<&str> = rt
            .iter()
            .map(|t| match t {
                CbResourceType::Document => "d",
                CbResourceType::Image => "i",
                CbResourceType::StyleSheet => "s",
                CbResourceType::Script => "j",
                CbResourceType::Font => "f",
                CbResourceType::Raw => "r",
                CbResourceType::SvgDocument => "v",
                CbResourceType::Media => "m",
                CbResourceType::Popup => "p",
            })
            .collect();
        names.sort_unstable();
        s.push('|');
        for n in names {
            s.push_str(n);
        }
    }
    if !r.trigger.load_type.is_empty() {
        s.push('|');
        for lt in &r.trigger.load_type {
            s.push(match lt {
                CbLoadType::FirstParty => '1',
                CbLoadType::ThirdParty => '3',
            });
        }
    }
    if let Some(ref d) = r.trigger.if_domain {
        s.push_str("|if:");
        s.push_str(&d.join(","));
    }
    if let Some(ref d) = r.trigger.unless_domain {
        s.push_str("|un:");
        s.push_str(&d.join(","));
    }
    s
}

#[derive(Debug, Clone)]
pub struct PreparedChunk {
    pub id: String,
    pub block_rules: Vec<CbRule>,
    pub tail_rules: Vec<CbRule>,
    pub is_cosmetic: bool,
}

impl PreparedChunk {
    fn to_json_bytes(&self) -> Option<Vec<u8>> {
        let total = self.block_rules.len() + self.tail_rules.len();
        if total == 0 {
            return None;
        }
        let mut combined = Vec::with_capacity(total);
        combined.extend(self.block_rules.iter().cloned());
        combined.extend(self.tail_rules.iter().cloned());
        serde_json::to_vec(&combined).ok()
    }
}

pub struct PreparedFilterBundle {
    pub fingerprint: String,
    pub chunks: Vec<PreparedChunk>,
    pub total_rules: usize,
}

/// Returns true if an `@@` exception line uses non-subresource / cosmetic-only / popup options
/// that `adblock::content_blocking` would otherwise mis-translate into a blanket `ignore-previous-rules`
/// matching all subresource types (e.g. `@@||ads.pinterest.com^$popup` or `@@||site^$elemhide`).
fn is_unsupported_exception_option(line: &str) -> bool {
    if !line.starts_with("@@") {
        return false;
    }
    let Some(dollar) = line.rfind('$') else {
        return false;
    };
    for raw_opt in line[dollar + 1..].split(',') {
        let opt = raw_opt.trim().to_ascii_lowercase();
        let key = opt.split('=').next().unwrap_or("");
        if matches!(
            key,
            "popup"
                | "document"
                | "doc"
                | "elemhide"
                | "ehide"
                | "specifichide"
                | "shide"
                | "generichide"
                | "ghide"
                | "inline-script"
                | "inline-font"
                | "all"
        ) {
            return true;
        }
    }
    false
}

fn collect_rules_from_text(
    text: &str,
    normalize_bare_domains: bool,
    badfilters: &HashSet<String>,
    block_rules: &mut Vec<CbRule>,
    exception_rules: &mut Vec<CbRule>,
    cosmetic_by_domain: &mut HashMap<Vec<String>, Vec<String>>,
    seen_keys: &mut HashSet<String>,
) {
    let parse_opts = ParseOptions::default();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('[') {
            continue;
        }
        if normalize_bare_domains && trimmed.starts_with('#') {
            continue;
        }
        let owned: String;
        let line: &str = if normalize_bare_domains && !trimmed.starts_with("||") {
            owned = format!("||{}^", trimmed);
            &owned
        } else {
            trimmed
        };
        if badfilters.contains(line) || is_unsupported_exception_option(line) {
            continue;
        }
        match parse_filter(line, true, parse_opts) {
            Ok(ParsedLine::Network(nf)) => {
                if nf.is_badfilter() {
                    continue;
                }
                match CbRuleEquivalent::try_from(nf) {
                    Ok(equiv) => {
                        for r in equiv {
                            if let Some(clean) = sanitize_cb_rule(r) {
                                let k = cb_rule_dedup_key(&clean);
                                if seen_keys.insert(k) {
                                    if clean.action.typ == CbType::IgnorePreviousRules {
                                        exception_rules.push(clean);
                                    } else {
                                        block_rules.push(clean);
                                    }
                                }
                            }
                        }
                    }
                    Err(CbRuleCreationFailure::NoSupportedNetworkOptions(flags))
                        if flags.intersects(
                            NetworkFilterMask::FROM_WEBSOCKET
                                | NetworkFilterMask::FROM_PING
                                | NetworkFilterMask::FROM_OTHER,
                        ) =>
                    {
                        if let Some(rules) = try_convert_raw_fallback(line) {
                            for clean in rules {
                                let k = cb_rule_dedup_key(&clean);
                                if seen_keys.insert(k) {
                                    if clean.action.typ == CbType::IgnorePreviousRules {
                                        exception_rules.push(clean);
                                    } else {
                                        block_rules.push(clean);
                                    }
                                }
                            }
                        }
                    }
                    Err(_) => {}
                }
            }
            Ok(ParsedLine::Cosmetic(cf)) => {
                if let Ok(rule) = CbRule::try_from(cf) {
                    // Only compile domain-scoped cosmetic rules into UserContentFilterStore;
                    // generic cosmetic rules are handled by UserStyleSheet + per-URL Engine CSS.
                    if let (Some(mut doms), None, Some(sel)) = (
                        rule.trigger.if_domain,
                        rule.trigger.unless_domain,
                        rule.action.selector,
                    ) {
                        doms.retain(|d| is_valid_webkit_domain(d));
                        for d in &mut doms {
                            if !d.starts_with('*') {
                                *d = format!("*{}", d);
                            }
                        }
                        if !doms.is_empty()
                            && doms.len() <= 24
                            && is_valid_webkit_css_selector(&sel)
                        {
                            doms.sort_unstable();
                            doms.dedup();
                            let entry = cosmetic_by_domain.entry(doms).or_default();
                            if !entry.iter().any(|s| s == &sel) {
                                entry.push(sel);
                            }
                        }
                    }
                }
            }
            Err(_) => {}
        }
    }
}

fn collect_badfilters(text: &str, out: &mut HashSet<String>) {
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('!') || !t.contains("badfilter") {
            continue;
        }
        if let Some(dollar) = t.rfind('$') {
            let pat = &t[..dollar];
            let opts: Vec<&str> = t[dollar + 1..]
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && *s != "badfilter")
                .collect();
            if opts.is_empty() {
                out.insert(pat.to_string());
            } else {
                out.insert(format!("{}${}", pat, opts.join(",")));
            }
        }
    }
}

/// Build the fast starter-only bundle (<15 ms compile) for immediate protection at launch.
pub fn prepare_starter_bundle() -> PreparedFilterBundle {
    let mut badfilters = HashSet::new();
    let mut block_rules = Vec::new();
    let mut exception_rules = Vec::new();
    let mut cosmetic_by_domain: HashMap<Vec<String>, Vec<String>> = HashMap::new();
    let mut seen = HashSet::new();

    collect_badfilters(raw_starter_rules(), &mut badfilters);
    collect_rules_from_text(
        raw_starter_rules(),
        false,
        &badfilters,
        &mut block_rules,
        &mut exception_rules,
        &mut cosmetic_by_domain,
        &mut seen,
    );
    collect_rules_from_text(
        LINUX_SUPPLEMENT_RULES,
        false,
        &badfilters,
        &mut block_rules,
        &mut exception_rules,
        &mut cosmetic_by_domain,
        &mut seen,
    );

    let mut tail_rules = exception_rules;
    tail_rules.push(ignore_previous_fp_documents());
    let total_rules = block_rules.len() + tail_rules.len();
    let starter_id = format!(
        "mb-{}-starter-{}",
        CACHE_VERSION,
        short_hash(&format!(
            "{}:{}",
            raw_starter_rules().len(),
            LINUX_SUPPLEMENT_RULES.len()
        ))
    );
    PreparedFilterBundle {
        fingerprint: starter_id.clone(),
        chunks: vec![PreparedChunk {
            id: starter_id,
            block_rules,
            tail_rules,
            is_cosmetic: false,
        }],
        total_rules,
    }
}

/// Parse all 14 Windows filter lists + starter rules from disk into WebKit Content Blocker chunks.
/// Runs strictly on a background thread and only when the disk cache fingerprint changes.
pub fn prepare_full_bundle_from_disk(cfg: ListConfig) -> PreparedFilterBundle {
    let fp = compute_webkit_filter_fingerprint(cfg);
    let fp_tag = &short_hash(&fp)[..10];
    let dir = lists_dir();

    let mut loaded_texts: Vec<(bool, String)> = Vec::new();
    loaded_texts.push((false, raw_starter_rules().to_string()));
    loaded_texts.push((false, LINUX_SUPPLEMENT_RULES.to_string()));

    for (filename, _url, kind) in LIST_SOURCES {
        if !list_enabled(*kind, cfg) {
            continue;
        }
        let path = dir.join(filename);
        if let Ok(content) = fs::read_to_string(&path) {
            loaded_texts.push((*filename == "urlhaus-malware-domains.txt", content));
        }
    }

    let mut badfilters = HashSet::new();
    for (bare, text) in &loaded_texts {
        if !bare {
            collect_badfilters(text, &mut badfilters);
        }
    }

    let mut block_rules = Vec::with_capacity(90_000);
    let mut exception_rules = Vec::with_capacity(8_000);
    let mut cosmetic_by_domain: HashMap<Vec<String>, Vec<String>> = HashMap::new();
    let mut seen = HashSet::with_capacity(110_000);

    for (bare, text) in &loaded_texts {
        collect_rules_from_text(
            text,
            *bare,
            &badfilters,
            &mut block_rules,
            &mut exception_rules,
            &mut cosmetic_by_domain,
            &mut seen,
        );
    }

    // Build tail rules appended to every network chunk: all @@ network exceptions + first-party doc guard
    let mut tail_rules = exception_rules;
    tail_rules.push(ignore_previous_fp_documents());

    let mut chunks = Vec::new();
    let mut total_rules = 0usize;

    for (idx, slice) in block_rules.chunks(MAX_BLOCK_RULES_PER_CHUNK).enumerate() {
        let br = slice.to_vec();
        total_rules += br.len() + tail_rules.len();
        chunks.push(PreparedChunk {
            id: format!("mb-{}-{}-net-{}", CACHE_VERSION, fp_tag, idx),
            block_rules: br,
            tail_rules: tail_rules.clone(),
            is_cosmetic: false,
        });
    }

    // Batch domain-specific cosmetic rules (up to 35 selectors per CbRule)
    let mut cosmetic_rules: Vec<CbRule> = Vec::new();
    for (doms, sels) in cosmetic_by_domain {
        for sel_batch in sels.chunks(35) {
            cosmetic_rules.push(CbRule {
                action: CbAction {
                    typ: CbType::CssDisplayNone,
                    selector: Some(sel_batch.join(", ")),
                },
                trigger: CbTrigger {
                    url_filter: ".*".to_string(),
                    if_domain: Some(doms.clone()),
                    ..Default::default()
                },
            });
        }
    }
    for (idx, slice) in cosmetic_rules.chunks(MAX_COSMETIC_RULES_PER_CHUNK).enumerate() {
        let cr = slice.to_vec();
        total_rules += cr.len();
        chunks.push(PreparedChunk {
            id: format!("mb-{}-{}-cos-{}", CACHE_VERSION, fp_tag, idx),
            block_rules: cr,
            tail_rules: Vec::new(),
            is_cosmetic: true,
        });
    }

    PreparedFilterBundle {
        fingerprint: fp,
        chunks,
        total_rules,
    }
}

/// Compile a single chunk into `UserContentFilterStore`, automatically bisecting if WebKit
/// ever rejects a rule or hits a DFA compile limit.
fn compile_chunk_with_bisect(
    store: FilterStoreHandle,
    chunk: PreparedChunk,
    on_done: Box<dyn FnOnce(Vec<(String, ContentFilterHandle)>)>,
) {
    let debug = std::env::var("MOON_DEBUG_LINUX").as_deref() == Ok("1");
    let Some(bytes) = chunk.to_json_bytes() else {
        on_done(Vec::new());
        return;
    };
    let id_ok = chunk.id.clone();
    let id_arg = chunk.id.clone();
    let json_kb = bytes.len() / 1024;
    let store_retry = store.clone();
    store_save_async(&store, &id_arg, &bytes, move |res| match res {
        Ok(handle) => {
            if debug {
                eprintln!(
                    "[moon-adblock] compiled {} ({} primary + {} tail rules, {} KB json)",
                    id_ok,
                    chunk.block_rules.len(),
                    chunk.tail_rules.len(),
                    json_kb
                );
            }
            on_done(vec![(id_ok, handle)]);
        }
        Err(e) => {
            if debug {
                eprintln!(
                    "[moon-adblock] compile failed for {} ({} rules): {}",
                    id_ok,
                    chunk.block_rules.len(),
                    e
                );
            }
            if chunk.block_rules.len() <= 1 {
                // Single bad rule: drop it
                on_done(Vec::new());
                return;
            }
            if chunk.block_rules.len() <= MIN_BISECT_CHUNK && chunk.is_cosmetic {
                // Skip tiny bad cosmetic batch quickly
                on_done(Vec::new());
                return;
            }
            let mid = chunk.block_rules.len() / 2;
            let left = PreparedChunk {
                id: format!("{}-a", chunk.id),
                block_rules: chunk.block_rules[..mid].to_vec(),
                tail_rules: chunk.tail_rules.clone(),
                is_cosmetic: chunk.is_cosmetic,
            };
            let right = PreparedChunk {
                id: format!("{}-b", chunk.id),
                block_rules: chunk.block_rules[mid..].to_vec(),
                tail_rules: chunk.tail_rules,
                is_cosmetic: chunk.is_cosmetic,
            };
            let store_r = store_retry.clone();
            compile_chunk_with_bisect(
                store_retry,
                left,
                Box::new(move |mut left_res| {
                    compile_chunk_with_bisect(
                        store_r,
                        right,
                        Box::new(move |right_res| {
                            left_res.extend(right_res);
                            on_done(left_res);
                        }),
                    );
                }),
            );
        }
    });
}

/// Sequentially compile a list of prepared chunks on the GTK main loop (actual DFA compilation
/// happens on WebKit's internal worker threads, so UI stays 100% responsive).
fn compile_chunks_sequential(
    store: FilterStoreHandle,
    mut remaining: Vec<PreparedChunk>,
    acc: Vec<(String, ContentFilterHandle)>,
    on_all_done: Box<dyn FnOnce(Vec<(String, ContentFilterHandle)>)>,
) {
    if remaining.is_empty() {
        on_all_done(acc);
        return;
    }
    let next = remaining.remove(0);
    let store_next = store.clone();
    compile_chunk_with_bisect(
        store,
        next,
        Box::new(move |mut built| {
            let mut acc_next = acc;
            acc_next.append(&mut built);
            compile_chunks_sequential(store_next, remaining, acc_next, on_all_done);
        }),
    );
}

/// Sequentially load cached filter IDs from `UserContentFilterStore` (~10 ms total).
fn load_cached_ids_sequential(
    store: FilterStoreHandle,
    mut remaining: Vec<String>,
    acc: Vec<ContentFilterHandle>,
    on_done: Box<dyn FnOnce(Option<Vec<ContentFilterHandle>>)>,
) {
    if remaining.is_empty() {
        on_done(Some(acc));
        return;
    }
    let id = remaining.remove(0);
    let store_next = store.clone();
    store_load_async(&store, &id, move |res| match res {
        Ok(handle) => {
            let mut acc_next = acc;
            acc_next.push(handle);
            load_cached_ids_sequential(store_next, remaining, acc_next, on_done);
        }
        Err(_) => {
            on_done(None);
        }
    });
}

static SYNC_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static SYNC_PENDING: AtomicBool = AtomicBool::new(false);

/// Clean up stale filter files in `UserContentFilterStore` that are no longer in the manifest.
fn prune_stale_filters(store: &FilterStoreHandle, keep_ids: &[String]) {
    let keep: HashSet<String> = keep_ids.iter().cloned().collect();
    struct State {
        store: FilterStoreHandle,
        keep: HashSet<String>,
    }
    unsafe extern "C" fn on_fetched(
        _source: *mut glib::gobject_ffi::GObject,
        res: *mut gio::ffi::GAsyncResult,
        user_data: glib::ffi::gpointer,
    ) {
        let st = Box::from_raw(user_data as *mut State);
        let raw_arr = ffi::webkit_user_content_filter_store_fetch_identifiers_finish(
            st.store.as_ptr(),
            res,
        );
        if raw_arr.is_null() {
            return;
        }
        let mut p = raw_arr;
        while !(*p).is_null() {
            if let Ok(id) = CStr::from_ptr(*p).to_str() {
                if !st.keep.contains(id)
                    && id.starts_with("mb-")
                    && !id.starts_with(&format!("mb-{}-starter-", CACHE_VERSION))
                {
                    store_remove_async(&st.store, id);
                }
            }
            p = p.add(1);
        }
        glib::ffi::g_strfreev(raw_arr);
    }
    let st = Box::new(State {
        store: store.clone(),
        keep,
    });
    unsafe {
        ffi::webkit_user_content_filter_store_fetch_identifiers(
            store.as_ptr(),
            ptr::null_mut(),
            Some(on_fetched),
            Box::into_raw(st) as glib::ffi::gpointer,
        );
    }
}

/// Immediately load or compile the tiny starter filter on the GTK main thread so blocking is active
/// from millisecond 0 even on a brand-new profile before the 14 upstream lists finish downloading.
pub fn init_starter_filter_on_main_thread(
    store: &FilterStoreHandle,
    on_ready: impl FnOnce(Vec<ContentFilterHandle>) + 'static,
) {
    let bundle = prepare_starter_bundle();
    let id = bundle.chunks[0].id.clone();
    let store_save = store.clone();
    let cb_cell = std::rc::Rc::new(std::cell::RefCell::new(Some(on_ready)));
    let cb_hit = cb_cell.clone();
    store_load_async(store, &id, move |res| match res {
        Ok(h) => {
            if let Some(cb) = cb_hit.borrow_mut().take() {
                cb(vec![h]);
            }
        }
        Err(_) => {
            compile_chunks_sequential(
                store_save,
                bundle.chunks,
                Vec::new(),
                Box::new(move |built| {
                    let handles: Vec<ContentFilterHandle> =
                        built.into_iter().map(|(_, h)| h).collect();
                    if let Some(cb) = cb_hit.borrow_mut().take() {
                        cb(handles);
                    }
                }),
            );
        }
    });
}

/// Synchronize the full 14-list WebKitGTK `UserContentFilterStore` cache with disk lists.
/// - Fast path: if `manifest.json` fingerprint matches current disk lists, loads pre-compiled
///   binary filters from disk in ~10 ms without touching JSON or parsing any rules.
/// - Slow path (first run or list update): parses lists on a background thread, compiles chunks
///   asynchronously via WebKit, caches manifest on disk, prunes old IDs, and installs into all tabs.
pub fn sync_full_filters<F>(app: AppHandle, state: Arc<SharedState>, on_installed: F)
where
    F: Fn(String, Vec<ContentFilterHandle>) + Send + Sync + 'static,
{
    sync_full_filters_dyn(app, state, Arc::new(on_installed));
}

fn sync_full_filters_dyn(
    app: AppHandle,
    state: Arc<SharedState>,
    on_installed: Arc<dyn Fn(String, Vec<ContentFilterHandle>) + Send + Sync>,
) {
    if SYNC_IN_FLIGHT.swap(true, Ordering::SeqCst) {
        SYNC_PENDING.store(true, Ordering::SeqCst);
        return;
    }

    let cfg = state.adblock.list_config();
    let target_fp = compute_webkit_filter_fingerprint(cfg);

    // Check if disk manifest already matches target_fp
    let cached_manifest: Option<FilterCacheManifest> = fs::read_to_string(manifest_path())
        .ok()
        .and_then(|s| serde_json::from_str::<FilterCacheManifest>(&s).ok())
        .filter(|m| m.fingerprint == target_fp && !m.filter_ids.is_empty());

    let app_main = app.clone();
    let state_next = state.clone();
    let on_inst_next = on_installed.clone();

    let finish_and_check_pending = move |app_fin: AppHandle,
                                         st_fin: Arc<SharedState>,
                                         cb_fin: Arc<
        dyn Fn(String, Vec<ContentFilterHandle>) + Send + Sync,
    >| {
        SYNC_IN_FLIGHT.store(false, Ordering::SeqCst);
        if SYNC_PENDING.swap(false, Ordering::SeqCst) {
            sync_full_filters_dyn(app_fin, st_fin, cb_fin);
        }
    };

    if let Some(manifest) = cached_manifest {
        let fp_hit = target_fp.clone();
        let ids = manifest.filter_ids.clone();
        let app_for_retry = app.clone();
        let _ = app_main.run_on_main_thread(move || {
            let Some(store) = FilterStoreHandle::new(&filters_store_dir()) else {
                finish_and_check_pending(app_for_retry, state_next, on_inst_next);
                return;
            };
            let app_fb = app_for_retry.clone();
            let st_fb = state_next.clone();
            let cb_fb = on_inst_next.clone();
            load_cached_ids_sequential(
                store,
                ids,
                Vec::new(),
                Box::new(move |loaded| {
                    if let Some(handles) = loaded {
                        if std::env::var("MOON_DEBUG_LINUX").as_deref() == Ok("1") {
                            eprintln!(
                                "[moon-adblock] loaded {} cached WebKit filters from disk",
                                handles.len()
                            );
                        }
                        cb_fb(fp_hit, handles);
                        SYNC_IN_FLIGHT.store(false, Ordering::SeqCst);
                        if SYNC_PENDING.swap(false, Ordering::SeqCst) {
                            sync_full_filters_dyn(app_fb, st_fb, cb_fb);
                        }
                    } else {
                        // Cache corrupted or missing: remove manifest and rebuild
                        let _ = fs::remove_file(manifest_path());
                        SYNC_IN_FLIGHT.store(false, Ordering::SeqCst);
                        sync_full_filters_dyn(app_fb, st_fb, cb_fb);
                    }
                }),
            );
        });
        return;
    }

    // Cache miss: parse all 14 lists into CbRule chunks on a background worker thread
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let bundle = prepare_full_bundle_from_disk(cfg);
        let debug = std::env::var("MOON_DEBUG_LINUX").as_deref() == Ok("1");
        if debug {
            eprintln!(
                "[moon-adblock] prepared {} chunks ({} total CbRules) on background thread",
                bundle.chunks.len(),
                bundle.total_rules
            );
        }
        let app_ui = app_bg.clone();
        let _ = app_bg.run_on_main_thread(move || {
            let Some(store) = FilterStoreHandle::new(&filters_store_dir()) else {
                finish_and_check_pending(app_ui, state_next, on_inst_next);
                return;
            };
            let fp_done = bundle.fingerprint.clone();
            let total_cb_rules = bundle.total_rules;
            let store_prune = store.clone();
            let app_fin = app_ui.clone();
            let st_fin = state_next.clone();
            let cb_fin = on_inst_next.clone();
            compile_chunks_sequential(
                store,
                bundle.chunks,
                Vec::new(),
                Box::new(move |built| {
                    let ids: Vec<String> = built.iter().map(|(id, _)| id.clone()).collect();
                    let handles: Vec<ContentFilterHandle> =
                        built.into_iter().map(|(_, h)| h).collect();
                    if !ids.is_empty() {
                        let manifest = FilterCacheManifest {
                            fingerprint: fp_done.clone(),
                            filter_ids: ids.clone(),
                            total_cb_rules,
                        };
                        let _ = fs::create_dir_all(filters_store_dir());
                        if let Ok(json) = serde_json::to_string_pretty(&manifest) {
                            let tmp = manifest_path().with_extension("json.tmp");
                            if fs::write(&tmp, json).is_ok() {
                                let _ = fs::rename(&tmp, manifest_path());
                            }
                        }
                        prune_stale_filters(&store_prune, &ids);
                        cb_fin(fp_done, handles);
                    }
                    SYNC_IN_FLIGHT.store(false, Ordering::SeqCst);
                    if SYNC_PENDING.swap(false, Ordering::SeqCst) {
                        sync_full_filters_dyn(app_fin, st_fin, cb_fin);
                    }
                }),
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_bundle_produces_valid_webkit_json_with_fp_doc_guard() {
        let bundle = prepare_starter_bundle();
        assert_eq!(bundle.chunks.len(), 1);
        let chunk = &bundle.chunks[0];
        assert!(chunk.block_rules.len() >= 200);
        assert!(chunk
            .tail_rules
            .iter()
            .any(|r| r.action.typ == CbType::IgnorePreviousRules));
        let json = chunk.to_json_bytes().expect("valid JSON");
        let parsed: Vec<CbRule> = serde_json::from_slice(&json).expect("deserializable CbRule array");
        assert_eq!(parsed.len(), chunk.block_rules.len() + chunk.tail_rules.len());
    }

    #[test]
    fn websocket_and_ping_rules_convert_to_raw_resource_type() {
        let rules = try_convert_raw_fallback("||ws.tracker.example^$websocket").expect("converted");
        assert_eq!(rules.len(), 1);
        let rt = rules[0].trigger.resource_type.as_ref().expect("resource_type");
        assert!(rt.contains(&CbResourceType::Raw));
    }

    #[test]
    fn popup_and_elemhide_exceptions_never_become_blanket_subresource_allowlists() {
        assert!(is_unsupported_exception_option("@@||ads.pinterest.com^$popup"));
        assert!(is_unsupported_exception_option("@@||example.com^$document"));
        assert!(is_unsupported_exception_option("@@||example.com^$elemhide"));
        assert!(!is_unsupported_exception_option("@@||cdn.example.com/ok.js$script,domain=example.org"));
        assert!(!is_unsupported_exception_option("||ads.pinterest.com^"));
    }

    #[test]
    fn regex_and_domain_validators_reject_invalid_webkit_syntax() {
        assert!(is_valid_webkit_regex(r"^[^:]+:(//)?([^/]+\.)?doubleclick\.net"));
        assert!(!is_valid_webkit_regex(r"foo{1,3}bar"));
        assert!(!is_valid_webkit_regex(r"(?=lookahead)"));
        assert!(!is_valid_webkit_regex(r"[z-a]"));
        assert!(is_valid_webkit_domain("*example.com"));
        assert!(!is_valid_webkit_domain("*"));
        assert!(!is_valid_webkit_domain("*.example.com"));
    }
}
