package com.moonbrowser.android.adblock

import java.net.URI

/**
 * Click-triggered popunder and $popup ad-redirect guard for Android.
 *
 * Blocks unwanted popunders and affiliate click-hijack tabs while keeping normal links and
 * OAuth / SSO sign-in popups (window.opener intact) working reliably.
 */
object PopupGuard {
    private val OAUTH_EXACT_OR_SUFFIX_HOSTS = listOf(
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
        "myaccount.google.com"
    )

    private val OAUTH_PATH_HOSTS = listOf(
        "discord.com",
        "discordapp.com",
        "epicgames.com",
        "x.com",
        "twitter.com",
        "facebook.com",
        "linkedin.com",
        "reddit.com",
        "twitch.tv"
    )

    private val POPUNDER_DOMAINS = listOf(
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
        "googlesyndication.com"
    )

    private val HIGH_PRECISION_PARAMS = listOf(
        "aff_click_id=",
        "popunder=",
        "pop_id=",
        "click_hash="
    )

    private val AFFILIATE_PARAMS = listOf(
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
        "pubid="
    )

    private val REDIRECTOR_PATHS = setOf(
        "/tl", "/tr", "/cl", "/click", "/out", "/go", "/redirect", "/redir",
        "/r", "/c", "/s", "/pop", "/jump", "/track", "/visit",
        "/afu.php", "/apu.php"
    )

    private fun hostMatchesList(host: String, list: List<String>): Boolean {
        val h = host.trimEnd('.').lowercase()
        return list.any { d -> h == d || h.endsWith(".$d") }
    }

    private fun isSameSite(hostA: String, hostB: String): Boolean {
        val a = hostA.trimEnd('.').lowercase()
        val b = hostB.trimEnd('.').lowercase()
        if (a.isEmpty() || b.isEmpty()) return false
        if (a == b) return true
        fun tail(h: String): String {
            val parts = h.split('.')
            return if (parts.size >= 2) "${parts[parts.size - 2]}.${parts[parts.size - 1]}" else h
        }
        return tail(a) == tail(b)
    }

    fun isOAuthOrSignInUrl(rawUrl: String): Boolean {
        val uri = try { URI(rawUrl) } catch (_: Exception) { return false }
        val host = uri.host?.lowercase() ?: return false
        if (hostMatchesList(host, OAUTH_EXACT_OR_SUFFIX_HOSTS)) return true
        val pathLower = (uri.rawPath ?: "").lowercase()
        if (hostMatchesList(host, OAUTH_PATH_HOSTS) &&
            (pathLower.contains("oauth") || pathLower.contains("login") ||
                pathLower.contains("signin") || pathLower.contains("authorize") ||
                pathLower.contains("sso"))
        ) {
            return true
        }
        if (host.startsWith("accounts.") || host.startsWith("login.") ||
            host.startsWith("signin.") || host.startsWith("auth.") ||
            host.startsWith("sso.") || host.startsWith("oauth.")
        ) {
            return true
        }
        return false
    }

    fun isClickHijackUrl(targetUrl: String, openerUrl: String): Boolean {
        val target = try { URI(targetUrl) } catch (_: Exception) { return false }
        val scheme = target.scheme?.lowercase() ?: return false
        if (scheme != "http" && scheme != "https") return false
        if (isOAuthOrSignInUrl(targetUrl)) return false
        val targetHost = target.host?.lowercase() ?: return false
        if (hostMatchesList(targetHost, POPUNDER_DOMAINS)) return true

        val openerHost = try { URI(openerUrl).host?.lowercase() ?: "" } catch (_: Exception) { "" }
        val crossSite = openerHost.isNotEmpty() && !isSameSite(targetHost, openerHost)
        val q = target.rawQuery?.lowercase() ?: return false

        if ((crossSite || openerHost.isEmpty()) && HIGH_PRECISION_PARAMS.any { q.contains(it) }) {
            return true
        }
        if (crossSite) {
            val hits = AFFILIATE_PARAMS.count { q.contains(it) }
            val pathLower = (target.rawPath ?: "").lowercase()
            val isRedirPath = pathLower in REDIRECTOR_PATHS ||
                pathLower.startsWith("/click/") ||
                pathLower.startsWith("/out/") ||
                pathLower.startsWith("/go/") ||
                pathLower.startsWith("/redirect/")
            if (hits >= 2 || (hits >= 1 && isRedirPath)) return true
        }
        return false
    }

    fun shouldBlockPopup(targetUrl: String, openerUrl: String, adBlock: AdBlockEngine?): Boolean {
        val trimmed = targetUrl.trim()
        if (trimmed.isEmpty() || trimmed.equals("about:blank", ignoreCase = true) ||
            (!trimmed.startsWith("http://", ignoreCase = true) && !trimmed.startsWith("https://", ignoreCase = true))
        ) {
            return false
        }
        if (isOAuthOrSignInUrl(trimmed)) return false
        if (adBlock != null && openerUrl.isNotEmpty() && !adBlock.isActiveForUrl(openerUrl)) {
            return false
        }
        if (isClickHijackUrl(trimmed, openerUrl)) return true
        if (adBlock != null) {
            val src = openerUrl.ifEmpty { trimmed }
            if (adBlock.shouldBlock(trimmed, src, isMainFrame = false)) return true
        }
        return false
    }

    const val POPUP_GUARD_SCRIPT: String = """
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
    if (isSameSite(h, location.hostname || '')) return false;
    var qs = u.search || '';
    if (HIJACK_PARAM_RE.test(qs)) return true;
    if (AFF_PARAM_RE.test(qs) && REDIR_PATH_RE.test(u.pathname || '')) return true;
    return false;
  }
  var origOpen = window.open;
  if (typeof origOpen === 'function') {
    window.open = function(url) {
      try { if (typeof url === 'string' && isBlockedPopupUrl(url)) return null; } catch (_) {}
      return origOpen.apply(this, arguments);
    };
  }
  var origAnchorClick = HTMLAnchorElement && HTMLAnchorElement.prototype && HTMLAnchorElement.prototype.click;
  if (typeof origAnchorClick === 'function') {
    HTMLAnchorElement.prototype.click = function() {
      try { if (!this.isConnected && this.href && isBlockedPopupUrl(this.href)) return; } catch (_) {}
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
          var op = parseFloat(cs.opacity);
          var zi = parseInt(cs.zIndex, 10) || 0;
          if ((cs.position === 'fixed' || cs.position === 'absolute') && (op < 0.05 || zi >= 1000)) {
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
"""
}
