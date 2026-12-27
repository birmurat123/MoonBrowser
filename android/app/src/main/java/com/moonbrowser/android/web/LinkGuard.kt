package com.moonbrowser.android.web

import java.net.URLDecoder

/**
 * Opt-in "Keep links in browser" and "Hide Open in App banners" helpers.
 * Pure Kotlin (no Android framework calls) so it is covered by plain unit tests.
 */
object LinkGuard {

    private val EXTERNAL_APP_SCHEMES = setOf("tel", "mailto", "sms", "smsto", "mms", "mmsto", "geo")

    fun schemeOf(url: String): String {
        val sb = StringBuilder()
        for (ch in url) {
            if (ch.code <= 0x20) continue
            if (ch == ':') return sb.toString()
            sb.append(ch.lowercaseChar())
        }
        return ""
    }

    fun isWebUrl(url: String): Boolean {
        val trimmed = url.trim()
        return trimmed.startsWith("http://", ignoreCase = true) ||
            trimmed.startsWith("https://", ignoreCase = true)
    }

    /**
     * In-page navigations the WebView may handle itself. External app schemes are allowed
     * only after a user gesture. Everything else is cancelled so a page cannot launch an app.
     */
    fun allowsWebViewNavigation(url: String, hasGesture: Boolean): Boolean {
        val scheme = schemeOf(url)
        if (scheme == "http" || scheme == "https" || scheme == "about" || scheme == "blob" || scheme == "moon") {
            return true
        }
        return hasGesture && scheme in EXTERNAL_APP_SCHEMES
    }

    /** Schemes that legitimately belong to another app (dialer, mail, messages, maps). */
    fun isExternalAppScheme(url: String): Boolean = schemeOf(url) in EXTERNAL_APP_SCHEMES

    fun isAppLinkScheme(url: String): Boolean {
        val s = schemeOf(url)
        return s == "intent" || s == "android-app"
    }

    /**
     * Resolves an intent:// or android-app:// link to a web URL that can be loaded in the browser.
     * Prefers S.browser_fallback_url, then rebuilds scheme://host/path from the intent's declared
     * scheme when that scheme is http or https. Returns null when nothing safe can be loaded.
     */
    fun resolveInBrowserUrl(raw: String): String? {
        val url = raw.trim()
        return when (schemeOf(url)) {
            "intent" -> resolveIntent(url)
            "android-app" -> resolveAndroidApp(url)
            else -> null
        }
    }

    private fun resolveIntent(url: String): String? {
        val marker = url.indexOf("#Intent;")
        val body = if (marker >= 0) url.substring("intent:".length, marker) else url.substring("intent:".length)
        val params = if (marker >= 0) {
            url.substring(marker + "#Intent;".length).removeSuffix("end").split(';')
        } else {
            emptyList()
        }

        var fallback: String? = null
        var scheme: String? = null
        for (p in params) {
            val eq = p.indexOf('=')
            if (eq <= 0) continue
            val key = p.substring(0, eq)
            val value = p.substring(eq + 1)
            if (key == "S.browser_fallback_url") fallback = decode(value)
            if (key == "scheme") scheme = value.lowercase()
        }
        if (fallback != null && isWebUrl(fallback) && !containsControl(fallback)) return fallback

        val cleanBody = body.removePrefix("//")
        if (cleanBody.isEmpty()) return null
        if (scheme == "http" || scheme == "https") {
            val rebuilt = scheme + "://" + cleanBody
            return if (containsControl(rebuilt)) null else rebuilt
        }
        // Some links put the web URL directly after "intent:" without a scheme parameter.
        if (scheme == null && isWebUrl(body)) return body
        return null
    }

    private fun resolveAndroidApp(url: String): String? {
        // android-app://<package>/<scheme>/<host>/<path>
        val rest = url.substringAfter("://", "")
        val parts = rest.split('/', limit = 3)
        if (parts.size < 3) return null
        val scheme = parts[1].lowercase()
        if (scheme != "http" && scheme != "https") return null
        val rebuilt = scheme + "://" + parts[2]
        return if (containsControl(rebuilt)) null else rebuilt
    }

    private fun decode(value: String): String? = try {
        URLDecoder.decode(value.replace("+", "%2B"), "UTF-8")
    } catch (_: Exception) {
        null
    }

    private fun containsControl(s: String): Boolean = s.any { it.code < 0x20 }

    /**
     * Cosmetic rule that hides common "Open in app" / "Continue in app" / "Get the app" sticky
     * banners and interstitials. Only display is changed; if a hidden banner left the page
     * scroll-locked, scrolling is restored.
     */
    val HIDE_APP_BANNERS_JS = """
        (function(){
          try {
            if (document.getElementById('moon-hide-app-banners')) return;
            var host = (location.hostname || '').toLowerCase();
            var common = [
              '[class*="open-in-app" i]', '[id*="open-in-app" i]', '[class*="openinapp" i]', '[id*="openinapp" i]',
              '[class*="app-banner" i]', '[id*="app-banner" i]', '[class*="appbanner" i]',
              '[id*="smartbanner" i]', '[class*="smartbanner" i]'
            ];
            var perSite = {
              'reddit.com': ['xpromo-app-selector', 'xpromo-bottom-sheet', 'xpromo-nsfw-blocking-container', '[bundlename="xpromo_bottom_sheet"]'],
              'youtube.com': ['ytm-mealbar-promo-renderer', '.mealbar-promo-renderer'],
              'x.com': ['[data-testid="BottomBar"]'],
              'twitter.com': ['[data-testid="BottomBar"]'],
              'instagram.com': ['div[role="dialog"] a[href*="instagram://"]'],
              'tiktok.com': ['[class*="DownloadBar"]', '[data-e2e="bottom-bar"]'],
              'pinterest.com': ['[data-test-id="app-upsell"]'],
              'medium.com': ['[data-testid="appPromo"]', '.branch-journeys-top', '.branch-banner-is-active .branch-journeys-top'],
              'quora.com': ['[class*="AppBanner"]']
            };
            var sels = common.slice();
            for (var d in perSite) {
              if (host === d || host.slice(-(d.length + 1)) === '.' + d) sels = sels.concat(perSite[d]);
            }
            var valid = [];
            sels.forEach(function(s){ try { document.querySelector(s); valid.push(s); } catch (e) {} });
            var rules = valid.map(function(s){ return s + '{display:none !important;}'; });
            if (host === 'instagram.com' || host.slice(-15) === '.instagram.com') {
              rules.push('div[role="dialog"]:has(a[href*="instagram://"]){display:none !important;}');
            }
            rules.push('html.moon-app-banner-hidden, body.moon-app-banner-hidden { overflow: auto !important; }');
            var st = document.createElement('style');
            st.id = 'moon-hide-app-banners';
            st.textContent = rules.join('\n');
            (document.head || document.documentElement).appendChild(st);
            function unlockScroll() {
              try {
                var b = document.body, h = document.documentElement;
                if (!b) return;
                var locked = /hidden|clip/.test(getComputedStyle(b).overflowY) || /hidden|clip/.test(getComputedStyle(h).overflowY);
                if (!locked) return;
                var banner = null;
                try { banner = document.querySelector(valid.join(',')); } catch (e) {}
                if (banner) { b.classList.add('moon-app-banner-hidden'); h.classList.add('moon-app-banner-hidden'); }
              } catch (e) {}
            }
            unlockScroll();
            setTimeout(unlockScroll, 1500);
          } catch (e) {}
        })();
    """.trimIndent()
}
