//! Click-triggered popunder and `$popup` ad-redirect guard.
//!
//! Blocks unwanted popunders and click-hijack tabs (e.g. invisible full-screen overlay anchors or
//! synthetic cross-origin `window.open` affiliate redirects) while preserving normal user links
//! and OAuth / SSO sign-in popups (`window.opener` intact).

use crate::adblock_engine::AdBlockManager;

/// Hosts that are always allowed as popups for sign-in, OAuth, SSO, and checkout flows.
const OAUTH_EXACT_OR_SUFFIX_HOSTS: &[&str] = &[
    "accounts.google.com",
    "appleid.apple.com",
    "idmsa.apple.com",
    "login.microsoftonline.com",
    "login.live.com",
    "login.microsoft.com",
    "github.com",
    "auth0.com",
    "okta.com",
    "oktapreview.com",
    "login.yahoo.com",
    "accounts.spotify.com",
    "store.steampowered.com",
    "steamcommunity.com",
    "paypal.com",
    "checkout.stripe.com",
    "js.stripe.com",
    "signin.aws.amazon.com",
    "id.twitch.tv",
    "passport.twitch.tv",
    "claude.ai",
    "accounts.youtube.com",
    "myaccount.google.com",
];

/// Hosts that are allowed as popups when navigating to OAuth/login/SSO paths.
const OAUTH_PATH_HOSTS: &[&str] = &[
    "discord.com",
    "discordapp.com",
    "epicgames.com",
    "x.com",
    "twitter.com",
    "facebook.com",
    "linkedin.com",
    "reddit.com",
    "twitch.tv",
];

/// Known popunder, click-hijack, and affiliate redirector ad networks.
const POPUNDER_DOMAINS: &[&str] = &[
    "fuse-cloud.com",
    "popads.net",
    "popcash.net",
    "propellerads.com",
    "onclickalgo.com",
    "onclickmax.com",
    "onclickperformance.com",
    "adcash.com",
    "exoclick.com",
    "juicyads.com",
    "trafficjunky.net",
    "trafficjunky.com",
    "hilltopads.net",
    "monetag.com",
    "clickadu.com",
    "richpush.co",
    "pushground.com",
    "twinrdsrv.com",
    "realsrv.com",
    "tsyndicate.com",
    "onclasrv.com",
    "algovid.com",
    "betteradsystem.com",
    "adsterra.com",
    "profitablegatecpm.com",
    "highperformanceformat.com",
    "topcreativeformat.com",
    "effectivegatecpm.com",
    "admaven.com",
    "adskeeper.com",
    "ero-advertising.com",
    "plugrush.com",
    "trafficstars.com",
    "zeroredirect1.com",
    "doubleclick.net",
    "googlesyndication.com",
];

fn host_matches_list(host: &str, list: &[&str]) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    list.iter().any(|&d| h == d || h.ends_with(&format!(".{d}")))
}

/// Coarse registrable-site comparison (last 2 labels, sufficient for cross-site popup heuristics).
fn is_same_site(host_a: &str, host_b: &str) -> bool {
    let a = host_a.trim_end_matches('.').to_ascii_lowercase();
    let b = host_b.trim_end_matches('.').to_ascii_lowercase();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let tail = |h: &str| -> String {
        let parts: Vec<&str> = h.split('.').collect();
        if parts.len() >= 2 {
            format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
        } else {
            h.to_string()
        }
    };
    tail(&a) == tail(&b)
}

/// Returns `true` if `raw_url` is an OAuth, SSO, or sign-in flow that must never be blocked.
pub fn is_oauth_or_signin_url(raw_url: &str) -> bool {
    let Ok(u) = url::Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = u.host_str() else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    if host_matches_list(&h, OAUTH_EXACT_OR_SUFFIX_HOSTS) {
        return true;
    }
    let path_lower = u.path().to_ascii_lowercase();
    if host_matches_list(&h, OAUTH_PATH_HOSTS)
        && (path_lower.contains("oauth")
            || path_lower.contains("login")
            || path_lower.contains("signin")
            || path_lower.contains("authorize")
            || path_lower.contains("sso"))
    {
        return true;
    }
    if h.starts_with("accounts.")
        || h.starts_with("login.")
        || h.starts_with("signin.")
        || h.starts_with("auth.")
        || h.starts_with("sso.")
        || h.starts_with("oauth.")
    {
        return true;
    }
    false
}

/// Heuristic detector for click-hijack / popunder affiliate redirect URLs.
pub fn is_click_hijack_url(target_url: &str, opener_url: &str) -> bool {
    let Ok(target) = url::Url::parse(target_url) else {
        return false;
    };
    if target.scheme() != "http" && target.scheme() != "https" {
        return false;
    }
    if is_oauth_or_signin_url(target_url) {
        return false;
    }
    let Some(target_host) = target.host_str() else {
        return false;
    };
    if host_matches_list(target_host, POPUNDER_DOMAINS) {
        return true;
    }

    let opener_host = url::Url::parse(opener_url)
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_string()))
        .unwrap_or_default();
    let cross_site = !opener_host.is_empty() && !is_same_site(target_host, &opener_host);

    if let Some(q) = target.query() {
        let ql = q.to_ascii_lowercase();
        let high_precision = [
            "aff_click_id=",
            "popunder=",
            "pop_id=",
            "click_hash=",
        ];
        if (cross_site || opener_host.is_empty())
            && high_precision.iter().any(|p| ql.contains(p))
        {
            return true;
        }

        if cross_site {
            let affiliate_params = [
                "click_id=",
                "clickid=",
                "zoneid=",
                "zone_id=",
                "bannerid=",
                "subid=",
                "sub_id=",
                "aff_id=",
                "affid=",
                "offer_id=",
                "pub_id=",
                "pubid=",
            ];
            let param_hits = affiliate_params.iter().filter(|p| ql.contains(*p)).count();
            let path_lower = target.path().to_ascii_lowercase();
            let is_redirector_path = matches!(
                path_lower.as_str(),
                "/tl" | "/tr" | "/cl" | "/click" | "/out" | "/go" | "/redirect" | "/redir"
                    | "/r" | "/c" | "/s" | "/pop" | "/jump" | "/track" | "/visit"
                    | "/afu.php" | "/apu.php"
            ) || path_lower.starts_with("/click/")
                || path_lower.starts_with("/out/")
                || path_lower.starts_with("/go/")
                || path_lower.starts_with("/redirect/");

            if param_hits >= 2 || (param_hits >= 1 && is_redirector_path) {
                return true;
            }
        }
    }

    false
}

/// Master decision function called from Windows `NewWindowRequested` and Linux `connect_create`.
pub fn should_block_popup(target_url: &str, opener_url: &str, adblock: &AdBlockManager) -> bool {
    let trimmed = target_url.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("about:blank")
        || (!trimmed.starts_with("http://") && !trimmed.starts_with("https://"))
    {
        return false;
    }
    if is_oauth_or_signin_url(trimmed) {
        return false;
    }
    if !opener_url.is_empty() && !adblock.is_active_for_url(opener_url) {
        return false;
    }
    if is_click_hijack_url(trimmed, opener_url) {
        return true;
    }
    let src = if opener_url.is_empty() { trimmed } else { opener_url };
    adblock.should_block(trimmed, src, "popup") || adblock.should_block(trimmed, src, "document")
}

/// Lightweight document-start JS guard injected in the top frame when shields are active.
/// Blocks synthetic cross-origin popunder `window.open` calls, detached `<a target="_blank">.click()`
/// traps, and invisible full-screen overlay anchors without touching normal links or OAuth popups.
pub const POPUP_GUARD_SCRIPT: &str = r#"
(function() {
  if (window.__moonPopupGuard) return;
  Object.defineProperty(window, '__moonPopupGuard', { value: true, writable: false, enumerable: false, configurable: true });

  var OAUTH_RE = /(^|\.)(accounts\.google\.com|appleid\.apple\.com|idmsa\.apple\.com|login\.microsoftonline\.com|login\.live\.com|github\.com|auth0\.com|okta\.com|claude\.ai|paypal\.com|checkout\.stripe\.com|id\.twitch\.tv)$/i;
  var POPUNDER_RE = /(^|\.)(fuse-cloud\.com|popads\.net|popcash\.net|propellerads\.com|onclickalgo\.com|onclickmax\.com|adcash\.com|exoclick\.com|juicyads\.com|trafficjunky\.(net|com)|hilltopads\.net|monetag\.com|clickadu\.com|richpush\.co|twinrdsrv\.com|realsrv\.com|tsyndicate\.com|onclasrv\.com|algovid\.com|adsterra\.com|profitablegatecpm\.com|highperformanceformat\.com|admaven\.com|doubleclick\.net)$/i;
  var HIJACK_PARAM_RE = /(?:[?&])(aff_click_id|popunder|pop_id|click_hash)=/i;
  var AFF_PARAM_RE = /(?:[?&])(click_id|clickid|zoneid|zone_id|bannerid|subid|aff_id|offer_id|pub_id)=/i;
  var REDIR_PATH_RE = /^\/(tl|tr|cl|click|out|go|redirect|redir|r|c|s|pop|jump|track|visit|afu\.php|apu\.php)(\/|$)/i;

  function isSameSite(a, b) {
    if (!a || !b) return false;
    a = a.toLowerCase(); b = b.toLowerCase();
    if (a === b) return true;
    var pa = a.split('.'), pb = b.split('.');
    if (pa.length < 2 || pb.length < 2) return false;
    return pa.slice(-2).join('.') === pb.slice(-2).join('.');
  }

  function isBlockedPopupUrl(raw) {
    if (!raw || typeof raw !== 'string') return false;
    var u;
    try { u = new URL(raw, location.href); } catch (_) { return false; }
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return false;
    var h = (u.hostname || '').toLowerCase();
    if (!h) return false;
    if (OAUTH_RE.test(h) || /^(accounts|login|signin|auth|sso|oauth)\./i.test(h)) return false;
    if (POPUNDER_RE.test(h)) return true;
    var cross = !isSameSite(h, location.hostname || '');
    if (!cross) return false;
    var qs = u.search || '';
    if (HIJACK_PARAM_RE.test(qs)) return true;
    if (AFF_PARAM_RE.test(qs) && REDIR_PATH_RE.test(u.pathname || '')) return true;
    return false;
  }

  var origOpen = window.open;
  if (typeof origOpen === 'function') {
    window.open = function(url) {
      try {
        if (typeof url === 'string' && isBlockedPopupUrl(url)) {
          return null;
        }
      } catch (_) {}
      return origOpen.apply(this, arguments);
    };
  }

  var origAnchorClick = HTMLAnchorElement && HTMLAnchorElement.prototype && HTMLAnchorElement.prototype.click;
  if (typeof origAnchorClick === 'function') {
    HTMLAnchorElement.prototype.click = function() {
      try {
        if (!this.isConnected && this.href && isBlockedPopupUrl(this.href)) {
          return;
        }
      } catch (_) {}
      return origAnchorClick.apply(this, arguments);
    };
  }

  document.addEventListener('click', function(e) {
    try {
      var el = e.target;
      var anchor = el && el.closest ? el.closest('a[href]') : null;
      if (!anchor) return;
      var href = anchor.getAttribute('href') || '';
      if (!href || href.charAt(0) === '#') return;
      if (isBlockedPopupUrl(anchor.href)) {
        e.preventDefault();
        e.stopImmediatePropagation();
        return;
      }
      if (anchor.target === '_blank' && !(anchor.textContent || '').trim()) {
        var r = anchor.getBoundingClientRect();
        var vw = window.innerWidth || 1, vh = window.innerHeight || 1;
        if (r.width >= vw * 0.5 && r.height >= vh * 0.5) {
          var cs = getComputedStyle(anchor);
          var pos = cs.position;
          var op = parseFloat(cs.opacity);
          var zi = parseInt(cs.zIndex, 10) || 0;
          if ((pos === 'fixed' || pos === 'absolute') && (op < 0.05 || zi >= 1000)) {
            var u = new URL(anchor.href, location.href);
            if (!isSameSite(u.hostname, location.hostname) && !OAUTH_RE.test(u.hostname)) {
              e.preventDefault();
              e.stopImmediatePropagation();
            }
          }
        }
      }
    } catch (_) {}
  }, true);
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_playzip_fuse_cloud_popunder() {
        let ab = AdBlockManager::new(true, crate::adblock_engine::ListConfig::default(), std::collections::HashSet::new());
        assert!(should_block_popup(
            "http://paychat.fuse-cloud.com/tl?a=1677&o=6587&aff_click_id=deadbeef1234",
            "https://playzip.com/",
            &ab
        ));
    }

    #[test]
    fn blocks_known_popunder_networks_and_affiliate_redirectors() {
        let ab = AdBlockManager::new(true, crate::adblock_engine::ListConfig::default(), std::collections::HashSet::new());
        for bad in [
            "https://serve.popads.net/c?site=123",
            "https://cdn.popcash.net/pop?id=9",
            "https://go.onclasrv.com/afu.php?zoneid=99999",
            "https://random-ad-domain.example/click?click_id=abc123&zoneid=42",
            "https://trk.other-site.example/go?aff_click_id=xyz",
            "http://promo.redirect.example/tl?clickid=998877",
        ] {
            assert!(
                should_block_popup(bad, "https://streaming-site.example/watch", &ab),
                "expected popup to be blocked: {bad}"
            );
        }
    }

    #[test]
    fn allows_oauth_and_signin_popups() {
        let ab = AdBlockManager::new(true, crate::adblock_engine::ListConfig::default(), std::collections::HashSet::new());
        for ok in [
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=123&click_id=ignored",
            "https://appleid.apple.com/auth/authorize?client_id=com.example",
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            "https://github.com/login/oauth/authorize?client_id=abc",
            "https://discord.com/oauth2/authorize?client_id=123",
            "https://claude.ai/login",
            "https://tenant.auth0.com/authorize?client_id=xyz",
            "https://checkout.stripe.com/c/pay/cs_live_123",
        ] {
            assert!(
                !should_block_popup(ok, "https://example-app.com/", &ab),
                "OAuth/sign-in popup must never be blocked: {ok}"
            );
        }
    }

    #[test]
    fn allows_normal_links_and_about_blank() {
        let ab = AdBlockManager::new(true, crate::adblock_engine::ListConfig::default(), std::collections::HashSet::new());
        assert!(!should_block_popup("", "https://example.com/", &ab));
        assert!(!should_block_popup("about:blank", "https://example.com/", &ab));
        assert!(!should_block_popup(
            "https://en.wikipedia.org/wiki/Rust_(programming_language)",
            "https://news.ycombinator.com/",
            &ab
        ));
        assert!(!should_block_popup(
            "https://playzip.com/game/chess",
            "https://playzip.com/",
            &ab
        ));
    }
}
