package com.moonbrowser.android.web

import android.annotation.SuppressLint
import android.app.Activity
import android.app.DownloadManager
import android.content.ContentValues
import android.content.Context
import android.content.MutableContextWrapper
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.print.PrintAttributes
import android.print.PrintManager
import android.provider.MediaStore
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.URLUtil
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.ProfileStore
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.ScriptHandler
import androidx.webkit.UserAgentMetadata
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebViewRenderProcess
import androidx.webkit.WebViewRenderProcessClient
import com.moonbrowser.android.adblock.AdBlockEngine
import com.moonbrowser.android.adblock.PopupGuard
import com.moonbrowser.android.privacy.BlockCategory
import com.moonbrowser.android.privacy.PrivacyUtils
import com.moonbrowser.android.privacy.SafeGuardEngine
import com.moonbrowser.android.privacy.SafeGuardHit
import java.io.ByteArrayInputStream
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

interface WebTabCallbacks {
    fun onPageStarted(tabId: String, url: String)
    fun onPageFinished(tabId: String, url: String, title: String, canGoBack: Boolean, canGoForward: Boolean)
    fun onProgressChanged(tabId: String, progress: Int)
    fun onTitleChanged(tabId: String, title: String)
    fun onShowCustomView(tabId: String, view: View, callback: WebChromeClient.CustomViewCallback)
    fun onHideCustomView(tabId: String)
    fun onResourceBlocked(tabId: String, category: BlockCategory)
    fun onHttpsBlocked(tabId: String, url: String, host: String)
    fun onSafeGuardBlocked(tabId: String, url: String, host: String, hit: SafeGuardHit)
    fun onTabUnresponsive(tabId: String, url: String, title: String)
    fun onTabResponsive(tabId: String)
    fun onTabRendererCrashed(tabId: String, url: String, title: String)
    fun onLoginDetected(tabId: String, incognito: Boolean, origin: String, username: String, password: String)
    fun onAutofillRequested(tabId: String, origin: String)
    fun onDownloadStarted(downloadId: Long, filename: String, url: String, tabId: String)
    fun onFindMatches(activeOrdinal: Int, count: Int)
    fun isHttpsOnlyEnabled(): Boolean
    fun isHttpHostAllowed(host: String): Boolean
    fun isSafeGuardHostAllowed(host: String): Boolean
    fun isDirectConnectionMode(): Boolean
    fun isFingerprintingProtected(): Boolean
    fun isCookieBannerBlockingEnabled(): Boolean
    fun isTrackingParamStripEnabled(): Boolean
    fun isAmpRedirectEnabled(): Boolean
    fun isAutoplayBlocked(): Boolean
    fun isHoverConverterEnabled(): Boolean
    fun isForceDarkForHost(host: String): Boolean
    fun getZoomForHost(host: String): Int
    fun isTabMuted(tabId: String): Boolean
    fun isGhostProxyReady(): Boolean
    fun webrtcAllowedDomains(): Set<String>
    fun sessionFarbleSeed(): Int
    fun isBackgroundPlaybackEnabled(): Boolean = false
    fun isKeepLinksInBrowser(): Boolean = false
    fun isHideOpenInAppBanners(): Boolean = false
    /** Wave 2 per-site controls snapshot; default = feature OFF (no effect). */
    fun siteControlRules(): SiteControlRules = SiteControlRules()
    /** Wave 3 opt-in hooks (all OFF by default). */
    fun isUserscriptsEnabled(): Boolean = false
    fun isMobileDevToolsEnabled(): Boolean = false
    fun onConsoleLog(tabId: String, entry: ConsoleLogEntry) {}
    fun onNetworkRequest(tabId: String, entry: NetworkLogEntry) {}
    /** window.open() from [openerTabId]: create a tab for the popup and return its id (null = block). */
    fun onPopupTabRequested(openerTabId: String): String?
    /** window.close() from a script-opened popup tab. */
    fun onPopupCloseRequested(tabId: String)
}

class TabWebViewPool(
    private val appContext: Context,
    private val adBlock: AdBlockEngine,
    private val safeGuard: SafeGuardEngine,
    private val callbacks: WebTabCallbacks,
    private val userscripts: UserscriptManager? = null
) {
    companion object {
        private const val AUTOFILL_GESTURE_WINDOW_MS = 5000L
        private val CHROME_VERSION_REGEX = Regex("Chrome/(\\d+)(?:\\.(\\d+\\.\\d+\\.\\d+))?")
        private val LEADING_VERSION_REGEX = Regex("^(\\d+)(?:\\.(\\d+\\.\\d+\\.\\d+))?")

        /**
         * Whether a settings update needs to touch the WebView proxy at all.
         * Unrelated Settings toggles (e.g. per-site controls) must not start WebView on the main thread.
         */
        fun proxyUpdateNeeded(
            previousMode: String, previousHost: String, previousPort: Int,
            nextMode: String, nextHost: String, nextPort: Int,
            overrideActive: Boolean
        ): Boolean {
            fun norm(mode: String, host: String, port: Int): Triple<String, String, Int> {
                val m = mode.trim().lowercase().ifBlank { "off" }
                val h = host.trim()
                return if (m == "off" || h.isBlank() || port <= 0) Triple("off", "", 0) else Triple(m, h, port)
            }
            val prev = norm(previousMode, previousHost, previousPort)
            val next = norm(nextMode, nextHost, nextPort)
            if (prev != next) return true
            // Proxy settings unchanged and off, but an override (e.g. Ghost/Orbot fallback) is active: clear it as before.
            return next.first == "off" && overrideActive
        }

        fun buildMobileChromeUserAgent(
            defaultUa: String?,
            webViewPackageVersion: String? = null
        ): String {
            val major = extractChromeMajorVersion(defaultUa, webViewPackageVersion)
            val isMobile = defaultUa == null || defaultUa.contains("Mobile", ignoreCase = true)
            val mobileToken = if (isMobile) "Mobile " else ""
            return "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/$major.0.0.0 ${mobileToken}Safari/537.36"
        }

        fun extractHttpOrigin(rawUrl: String?): String? {
            if (rawUrl.isNullOrBlank()) return null
            return try {
                val u = Uri.parse(rawUrl)
                val scheme = u.scheme?.lowercase() ?: return null
                val host = u.host?.takeIf { it.isNotBlank() } ?: return null
                if (scheme != "http" && scheme != "https") return null
                val port = if (u.port > 0 && u.port != 80 && u.port != 443) ":${u.port}" else ""
                "$scheme://$host$port"
            } catch (_: Exception) {
                null
            }
        }

        private val RESERVED_DOWNLOAD_NAMES = setOf(
            "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$",
            "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
            "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"
        )

        fun isBlockedScheme(rawUrl: String): Boolean {
            // Strip ASCII control characters and surrounding whitespace to prevent scheme smuggling
            val sb = StringBuilder(rawUrl.length)
            for (ch in rawUrl) {
                if (ch.code > 0x20) sb.append(ch.lowercaseChar())
            }
            val l = sb.toString()
            return l.startsWith("file:") ||
                l.startsWith("content:") ||
                l.startsWith("javascript:") ||
                l.startsWith("vbscript:") ||
                l.startsWith("intent:") ||
                l.startsWith("android-app:") ||
                l.startsWith("data:text/html") ||
                l.startsWith("data:application/xhtml") ||
                l.startsWith("data:image/svg")
        }

        fun sanitizeDownloadFilename(raw: String): String {
            var leaf = raw.substringAfterLast('/').substringAfterLast('\\')
            // Strip drive-letter prefixes such as "C:secret.txt" for cross-platform safety
            if (leaf.length >= 2 && leaf[0].isLetter() && leaf[1] == ':') {
                leaf = leaf.substring(2)
            }
            val sb = StringBuilder(leaf.length)
            for (ch in leaf) {
                val code = ch.code
                if (Character.isISOControl(ch) ||
                    code in 0x202A..0x202E ||
                    code in 0x2066..0x2069 ||
                    code == 0x200E || code == 0x200F || code == 0xFEFF ||
                    ch == '<' || ch == '>' || ch == ':' || ch == '"' ||
                    ch == '/' || ch == '\\' || ch == '|' || ch == '?' || ch == '*'
                ) continue
                sb.append(ch)
            }
            val trimmed = sb.toString().trim { it.isWhitespace() || it == '.' }
            var safe = if (trimmed.isEmpty() || trimmed == "..") "download" else trimmed

            // Cap length at 180 chars while preserving extension (up to 16 chars)
            val maxLen = 180
            if (safe.length > maxLen) {
                val dot = safe.lastIndexOf('.')
                val extLen = if (dot >= 0) safe.length - dot else 0
                safe = if (dot > 0 && extLen in 2..16) {
                    val ext = safe.substring(dot)
                    val keep = (maxLen - extLen).coerceAtLeast(0)
                    val stem = safe.substring(0, minOf(dot, keep)).trimEnd { it.isWhitespace() || it == '.' }
                    if (stem.isEmpty()) "download$ext" else "$stem$ext"
                } else {
                    safe.take(maxLen).trimEnd { it.isWhitespace() || it == '.' }.ifEmpty { "download" }
                }
            }

            val stemUpper = safe.substringBefore('.').trim().uppercase()
            if (stemUpper in RESERVED_DOWNLOAD_NAMES) {
                safe = "_$safe"
            }
            return safe
        }

        fun extractChromeMajorVersion(
            defaultUa: String?,
            webViewPackageVersion: String? = null
        ): String {
            val fromUa = defaultUa?.let { CHROME_VERSION_REGEX.find(it)?.groupValues?.getOrNull(1) }
            if (!fromUa.isNullOrEmpty()) return fromUa
            val fromPkg = webViewPackageVersion?.trim()
                ?.let { LEADING_VERSION_REGEX.find(it)?.groupValues?.getOrNull(1) }
            if (!fromPkg.isNullOrEmpty()) return fromPkg
            return "134"
        }
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val revocationExecutor = Executors.newSingleThreadExecutor()
    private val activeViews = HashMap<String, WebView>()
    private val hungRenderers = ConcurrentHashMap<String, WebViewRenderProcess>()
    private val ghostTabIds = ConcurrentHashMap.newKeySet<String>()

    /**
     * True when a Private/Ghost tab ran on a WebView without multi-profile support, so its
     * cookies landed in the shared default cookie store and must be purged afterwards.
     */
    @Volatile
    private var fallbackPrivateCookiesDirty = false

    /** Tab ids known to be normal (non-Private/Ghost), including sleeping ones, for cookie snapshots. */
    private val normalTabIds = ConcurrentHashMap.newKeySet<String>()
    private val fallbackPrivateTabIds = ConcurrentHashMap.newKeySet<String>()
    /** Normal-tab cookies (url -> Cookie header) captured before the first fallback Private/Ghost tab. */
    private val normalCookieSnapshot = ConcurrentHashMap<String, String>()
    /** True while the async wipe+restore after the last fallback Private/Ghost tab is still running. */
    @Volatile
    private var fallbackCookieCleanupPending = false

    private fun isMultiProfileSupported(): Boolean = try {
        WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)
    } catch (_: Throwable) {
        false
    }
    private val docStartHandlers = HashMap<String, ScriptHandler>()
    private val contextWrappers = HashMap<String, MutableContextWrapper>()
    private val savedBundles = HashMap<String, Bundle>()
    private val tabCurrentUrls = ConcurrentHashMap<String, String>()
    private val popupOpenerUrls = ConcurrentHashMap<String, String>()

    /** True while a proxy override set through [applyProxyOverride] is active. */
    @Volatile
    private var proxyOverrideActive = false

    fun isProxyOverrideActive(): Boolean = proxyOverrideActive

    fun applyProxyOverride(mode: String, host: String, port: Int): Boolean {
        return try {
            val clearing = mode == "off" || host.trim().isBlank() || port <= 0
            // ProxyController.getInstance() starts Chromium synchronously on the caller thread.
            // With no override active there is nothing to clear, so never start WebView just for that.
            if (clearing && !proxyOverrideActive) return true
            if (!WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) return false
            val ctrl = ProxyController.getInstance()
            val cleanHost = host.trim()
            if (mode == "off" || cleanHost.isBlank() || port <= 0) {
                ctrl.clearProxyOverride({ it.run() }, {})
                proxyOverrideActive = false
                true
            } else {
                val proxyUrl = when (mode.lowercase()) {
                    "socks5" -> "socks5://$cleanHost:$port"
                    "http" -> "http://$cleanHost:$port"
                    else -> return false
                }
                val cfg = ProxyConfig.Builder()
                    .addProxyRule(proxyUrl)
                    .addBypassRule("127.0.0.1")
                    .addBypassRule("localhost")
                    .build()
                ctrl.setProxyOverride(cfg, { it.run() }, {})
                proxyOverrideActive = true
                true
            }
        } catch (_: Throwable) {
            false
        }
    }

    private fun attachDocumentStartPrivacyScript(tabId: String, wv: WebView, isGhost: Boolean = tabId in ghostTabIds) {
        try {
            if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                docStartHandlers.remove(tabId)?.remove()
                val script = BrowserScripts.buildPrivacyShieldScript(
                    sessionSeed = callbacks.sessionFarbleSeed(),
                    fpOn = callbacks.isFingerprintingProtected(),
                    cookieOn = callbacks.isCookieBannerBlockingEnabled(),
                    stripOn = callbacks.isTrackingParamStripEnabled(),
                    ampOn = callbacks.isAmpRedirectEnabled(),
                    disabledDomains = adBlock.disabledDomainsSnapshot(),
                    webrtcAllowedDomains = callbacks.webrtcAllowedDomains(),
                    isGhost = isGhost
                )
                val fullScript = if (callbacks.isBackgroundPlaybackEnabled()) {
                    script + "\n" + BackgroundPlayback.VISIBILITY_SHIM_JS
                } else {
                    script
                }
                docStartHandlers[tabId] = WebViewCompat.addDocumentStartJavaScript(wv, fullScript, setOf("*"))
            }
        } catch (_: Throwable) {
        }
    }

    fun refreshDocumentStartScripts(reloadTabId: String? = null) {
        for ((tid, wv) in activeViews) {
            attachDocumentStartPrivacyScript(tid, wv)
            if (tid == reloadTabId) {
                wv.reload()
            }
        }
    }

    fun hasView(tabId: String): Boolean = activeViews.containsKey(tabId)
    fun activeWebViewCount(): Int = activeViews.size

    fun detachActivityContext() {
        for (wrapper in contextWrappers.values) {
            wrapper.baseContext = appContext
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    fun getOrCreate(tabId: String, url: String, incognito: Boolean, uiContext: Context? = null, isGhost: Boolean = false): WebView {
        if (isGhost) ghostTabIds.add(tabId)
        if (incognito || isGhost) {
            normalTabIds.remove(tabId)
        } else {
            normalTabIds.add(tabId)
            if (url.startsWith("http://") || url.startsWith("https://")) tabCurrentUrls.putIfAbsent(tabId, url)
        }
        activeViews[tabId]?.let { existing ->
            if (uiContext != null) {
                contextWrappers[tabId]?.baseContext = uiContext
            }
            return existing
        }

        val lastUserGestureAt = java.util.concurrent.atomic.AtomicLong(0L)
        val wrapper = MutableContextWrapper(uiContext ?: appContext)
        contextWrappers[tabId] = wrapper

        val wv = WebView(wrapper).apply {
            // Record real user touches/keys so password autofill can require a recent user gesture.
            setOnTouchListener { _, ev ->
                if (ev.actionMasked == MotionEvent.ACTION_DOWN) lastUserGestureAt.set(SystemClock.elapsedRealtime())
                false
            }
            setOnKeyListener { _, _, ev ->
                if (ev.action == KeyEvent.ACTION_DOWN) lastUserGestureAt.set(SystemClock.elapsedRealtime())
                false
            }
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(Color.parseColor("#0B0D14"))
        }

        val effectiveIncognito = incognito || isGhost
        if (effectiveIncognito) {
            if (isMultiProfileSupported()) {
                try {
                    WebViewCompat.setProfile(wv, if (isGhost) "Ghost" else "Incognito")
                } catch (_: Exception) {
                    // Profile isolation failed: this private tab uses the shared cookie store.
                    beginFallbackPrivateSession(tabId)
                }
            } else {
                beginFallbackPrivateSession(tabId)
            }
        }
        // Note: leftover private cookies are NOT purged here. activeViews excludes sleeping normal tabs,
        // so a full wipe here could log out sleeping normal tabs. destroyTab()/destroyAll() handle cleanup
        // using the real tab list (hasNormalTabs).

        val pkgVersion = try {
            WebViewCompat.getCurrentWebViewPackage(appContext)?.versionName
        } catch (_: Throwable) {
            null
        }
        wv.settings.apply {
            val rawUa = userAgentString
            val majorVer = extractChromeMajorVersion(rawUa, pkgVersion)
            val fullVer = pkgVersion?.takeIf { it.startsWith("$majorVer.") } ?: "$majorVer.0.0.0"
            val isMobile = rawUa == null || rawUa.contains("Mobile", ignoreCase = true)
            userAgentString = buildMobileChromeUserAgent(rawUa, pkgVersion)
            try {
                if (WebViewFeature.isFeatureSupported(WebViewFeature.USER_AGENT_METADATA)) {
                    val brands = listOf(
                        UserAgentMetadata.BrandVersion.Builder()
                            .setBrand("Chromium").setMajorVersion(majorVer).setFullVersion(fullVer).build(),
                        UserAgentMetadata.BrandVersion.Builder()
                            .setBrand("Google Chrome").setMajorVersion(majorVer).setFullVersion(fullVer).build(),
                        UserAgentMetadata.BrandVersion.Builder()
                            .setBrand("Not:A-Brand").setMajorVersion("24").setFullVersion("24.0.0.0").build()
                    )
                    val meta = UserAgentMetadata.Builder()
                        .setBrandVersionList(brands)
                        .setFullVersion(fullVer)
                        .setPlatform("Android")
                        .setPlatformVersion("${Build.VERSION.RELEASE}.0.0")
                        .setMobile(isMobile)
                        .setModel("")
                        .build()
                    WebSettingsCompat.setUserAgentMetadata(this, meta)
                }
            } catch (_: Throwable) {
            }
            // Strip X-Requested-With app-identity leakage header when supported
            try {
                if (WebViewFeature.isFeatureSupported(WebViewFeature.REQUESTED_WITH_HEADER_ALLOW_LIST)) {
                    WebSettingsCompat.setRequestedWithHeaderOriginAllowList(this, emptySet())
                }
            } catch (_: Throwable) {
            }
            javaScriptEnabled = true
            domStorageEnabled = !effectiveIncognito
            databaseEnabled = !effectiveIncognito
            allowFileAccess = false
            allowContentAccess = false
            @Suppress("DEPRECATION")
            allowFileAccessFromFileURLs = false
            @Suppress("DEPRECATION")
            allowUniversalAccessFromFileURLs = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            // Real popups (OAuth / sign-in) need multi-window support so window.opener survives;
            // onCreateWindow only honors user-gesture popups (popup blocker).
            setSupportMultipleWindows(true)
            javaScriptCanOpenWindowsAutomatically = true
            safeBrowsingEnabled = true
            mediaPlaybackRequiresUserGesture = callbacks.isAutoplayBlocked()
            applySiteControls(this, tabCurrentUrls[tabId] ?: url)
            setSupportZoom(true)
            builtInZoomControls = true
            displayZoomControls = false
            useWideViewPort = true
            loadWithOverviewMode = true
            cacheMode = if (effectiveIncognito) WebSettings.LOAD_NO_CACHE else WebSettings.LOAD_DEFAULT
            if (effectiveIncognito) {
                @Suppress("DEPRECATION")
                saveFormData = false
            }
        }

        CookieManager.getInstance().setAcceptCookie(true)
        CookieManager.getInstance().setAcceptThirdPartyCookies(wv, false)

        // Inject Privacy Shield (WebRTC block + session+site farbling + storage-access block)
        // at document start in ALL frames before any page JS runs!
        attachDocumentStartPrivacyScript(tabId, wv, isGhost)

        wv.setFindListener { activeMatchOrdinal, numberOfMatches, _ ->
            mainHandler.post { callbacks.onFindMatches(activeMatchOrdinal, numberOfMatches) }
        }

        wv.addJavascriptInterface(object {
            @JavascriptInterface
            fun onLoginSubmit(origin: String, username: String, password: String) {
                // Security: ALWAYS derive authentic origin from native tracked WebView URL, never trust JS string
                val nativeOrigin = extractHttpOrigin(tabCurrentUrls[tabId]) ?: return
                if (password.isNotBlank()) {
                    mainHandler.post {
                        callbacks.onLoginDetected(tabId, incognito, nativeOrigin, username, password)
                    }
                }
            }

            @JavascriptInterface
            fun onAutofillReady(origin: String) {
                // Security: page JS can call this bridge directly, so require a recent real user
                // touch/key on this WebView, and never autofill private/Ghost tabs.
                if (incognito || tabId in ghostTabIds) return
                val last = lastUserGestureAt.get()
                if (last == 0L || SystemClock.elapsedRealtime() - last > AUTOFILL_GESTURE_WINDOW_MS) return
                // Security: prevent cross-origin credential spoofing via native URL origin verification
                val nativeOrigin = extractHttpOrigin(tabCurrentUrls[tabId]) ?: return
                mainHandler.post {
                    callbacks.onAutofillRequested(tabId, nativeOrigin)
                }
            }

            @JavascriptInterface
            fun onFingerprintBlocked(api: String) {
                mainHandler.post {
                    callbacks.onResourceBlocked(tabId, BlockCategory.FINGERPRINTER)
                }
            }

            @JavascriptInterface
            fun onCookieBannerBlocked() {
                mainHandler.post {
                    callbacks.onResourceBlocked(tabId, BlockCategory.COOKIE_BANNER)
                }
            }
        }, "MoonVaultBridge")

        wv.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                callbacks.onProgressChanged(tabId, newProgress)
            }

            override fun onReceivedTitle(view: WebView?, title: String?) {
                if (!title.isNullOrBlank()) {
                    callbacks.onTitleChanged(tabId, title)
                }
            }

            override fun onShowCustomView(view: View?, callback: CustomViewCallback?) {
                if (view != null && callback != null) {
                    callbacks.onShowCustomView(tabId, view, callback)
                } else {
                    super.onShowCustomView(view, callback)
                }
            }

            override fun onHideCustomView() {
                callbacks.onHideCustomView(tabId)
                super.onHideCustomView()
            }

            override fun onCreateWindow(view: WebView?, isDialog: Boolean, isUserGesture: Boolean, resultMsg: android.os.Message?): Boolean {
                if (!isUserGesture || resultMsg == null) return false
                val transport = resultMsg.obj as? WebView.WebViewTransport ?: return false
                val popupId = callbacks.onPopupTabRequested(tabId) ?: return false
                popupOpenerUrls[popupId] = tabCurrentUrls[tabId].orEmpty()
                // Same profile / cookie jar (and Ghost proxy) as the opener; WebView keeps window.opener.
                val popup = getOrCreate(popupId, "", incognito, contextWrappers[tabId]?.baseContext, tabId in ghostTabIds)
                transport.webView = popup
                resultMsg.sendToTarget()
                return true
            }

            override fun onConsoleMessage(consoleMessage: android.webkit.ConsoleMessage?): Boolean {
                if (consoleMessage != null && callbacks.isMobileDevToolsEnabled()) {
                    callbacks.onConsoleLog(
                        tabId,
                        ConsoleLogEntry(
                            level = consoleMessage.messageLevel()?.name ?: "LOG",
                            message = consoleMessage.message().orEmpty().take(1000),
                            sourceId = consoleMessage.sourceId().orEmpty().take(200),
                            lineNumber = consoleMessage.lineNumber()
                        )
                    )
                }
                return super.onConsoleMessage(consoleMessage)
            }

            override fun onCloseWindow(window: WebView?) {
                mainHandler.post { callbacks.onPopupCloseRequested(tabId) }
            }
        }

        wv.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                val targetUrl = request?.url?.toString() ?: return false
                if (callbacks.isKeepLinksInBrowser() && LinkGuard.isAppLinkScheme(targetUrl)) {
                    // Opt-in: stay in the browser by loading the web fallback of app links.
                    val fallback = LinkGuard.resolveInBrowserUrl(targetUrl)
                    if (fallback != null && view != null && !(tabId in ghostTabIds && !callbacks.isGhostProxyReady())) {
                        loadUrlChecked(tabId, view, fallback)
                    }
                    return true
                }
                if (isBlockedScheme(targetUrl)) {
                    return true
                }
                if (!LinkGuard.allowsWebViewNavigation(targetUrl, request?.hasGesture() == true)) {
                    return true
                }
                val openerUrl = popupOpenerUrls.remove(tabId)
                if (openerUrl != null && PopupGuard.shouldBlockPopup(targetUrl, openerUrl, adBlock)) {
                    mainHandler.post { callbacks.onPopupCloseRequested(tabId) }
                    return true
                }
                // Ghost Tab fail-closed: NEVER navigate directly if proxy/Tor is not ready
                if (tabId in ghostTabIds && !callbacks.isGhostProxyReady()) {
                    return true
                }
                if (targetUrl.startsWith("http://", ignoreCase = true) ||
                    targetUrl.startsWith("https://", ignoreCase = true)
                ) {
                    val sgHost = AdBlockEngine.extractHost(targetUrl)
                    if (sgHost.isNotEmpty() && !callbacks.isSafeGuardHostAllowed(sgHost)) {
                        val hit = safeGuard.checkNavigation(targetUrl)
                        if (hit != null) {
                            callbacks.onSafeGuardBlocked(tabId, targetUrl, sgHost, hit)
                            return true
                        }
                        if (targetUrl.startsWith("https://", ignoreCase = true)) {
                            scheduleRevocationCheckIfDirect(tabId, targetUrl)
                        }
                    }
                    if (adBlock.isActiveForUrl(targetUrl)) {
                        val cleaned = PrivacyUtils.sanitizeNavigationUrl(
                            targetUrl,
                            callbacks.isTrackingParamStripEnabled(),
                            callbacks.isAmpRedirectEnabled()
                        )
                        if (cleaned != targetUrl && view != null) {
                            loadUrlChecked(tabId, view, cleaned)
                            return true
                        }
                    }
                }
                if (targetUrl.startsWith("http://", ignoreCase = true) && callbacks.isHttpsOnlyEnabled()) {
                    val host = AdBlockEngine.extractHost(targetUrl)
                    if (!callbacks.isHttpHostAllowed(host)) {
                        callbacks.onHttpsBlocked(tabId, targetUrl, host)
                        return true
                    }
                }
                return false
            }

            override fun onPageStarted(view: WebView?, pageUrl: String?, favicon: Bitmap?) {
                val u = pageUrl ?: return
                tabCurrentUrls[tabId] = u
                callbacks.onPageStarted(tabId, u)
                view?.settings?.let { applySiteControls(it, u) }
                if (callbacks.isBackgroundPlaybackEnabled() && !WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                    view?.evaluateJavascript(BackgroundPlayback.VISIBILITY_SHIM_JS, null)
                }
                if (adBlock.isActiveForUrl(u)) {
                    // Fallback if WebView runtime doesn't support DOCUMENT_START_SCRIPT
                    if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                        val privJs = BrowserScripts.buildPrivacyShieldScript(
                            sessionSeed = callbacks.sessionFarbleSeed(),
                            fpOn = callbacks.isFingerprintingProtected(),
                            cookieOn = callbacks.isCookieBannerBlockingEnabled(),
                            stripOn = callbacks.isTrackingParamStripEnabled(),
                            ampOn = callbacks.isAmpRedirectEnabled(),
                            disabledDomains = adBlock.disabledDomainsSnapshot(),
                            webrtcAllowedDomains = callbacks.webrtcAllowedDomains()
                        )
                        view?.evaluateJavascript(privJs, null)
                    }
                    view?.evaluateJavascript(BrowserScripts.GOOGLE_PROMO_BLOCK_SCRIPT, null)
                    view?.evaluateJavascript(BrowserScripts.YOUTUBE_ADBLOCK_SCRIPT, null)
                }
            }

            override fun onPageFinished(view: WebView?, pageUrl: String?) {
                val u = pageUrl ?: return
                tabCurrentUrls[tabId] = u
                val title = view?.title?.ifBlank { u } ?: u
                callbacks.onPageFinished(
                    tabId,
                    u,
                    title,
                    view?.canGoBack() ?: false,
                    view?.canGoForward() ?: false
                )
                val host = AdBlockEngine.extractHost(u)
                val siteRulesForZoom = callbacks.siteControlRules()
                if (host.isNotEmpty()) {
                    view?.settings?.textZoom = if (siteRulesForZoom.enabled) {
                        SiteControls.zoomForHost(host, siteRulesForZoom)
                    } else {
                        callbacks.getZoomForHost(host)
                    }
                    if (callbacks.isForceDarkForHost(host)) {
                        view?.evaluateJavascript(BrowserScripts.buildForceDarkJs(true), null)
                    }
                }
                if (adBlock.isActiveForUrl(u)) {
                    val sels = adBlock.cosmeticSelectorsForUrl(u)
                    val cosJs = BrowserScripts.buildCosmeticInjectJs(sels)
                    if (cosJs.isNotEmpty()) view?.evaluateJavascript(cosJs, null)
                    view?.evaluateJavascript(BrowserScripts.GOOGLE_PROMO_BLOCK_SCRIPT, null)
                    view?.evaluateJavascript(BrowserScripts.YOUTUBE_ADBLOCK_SCRIPT, null)
                }
                if (callbacks.isHideOpenInAppBanners()) {
                    view?.evaluateJavascript(LinkGuard.HIDE_APP_BANNERS_JS, null)
                }
                if (callbacks.isBackgroundPlaybackEnabled() && !WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                    view?.evaluateJavascript(BackgroundPlayback.VISIBILITY_SHIM_JS, null)
                }
                if (callbacks.isHoverConverterEnabled()) {
                    view?.evaluateJavascript(BrowserScripts.HOVER_CONVERTER_SCRIPT, null)
                }
                if (callbacks.isTabMuted(tabId)) {
                    view?.evaluateJavascript(BrowserScripts.buildMuteMediaJs(true), null)
                }
                if (!incognito && callbacks.isUserscriptsEnabled() && userscripts != null && userscripts.hasEnabledScripts()) {
                    for (usJs in userscripts.scriptsForUrl(u, false, globallyEnabled = true)) {
                        view?.evaluateJavascript(usJs, null)
                    }
                }
                view?.evaluateJavascript(BrowserScripts.PASSWORD_BRIDGE_SCRIPT, null)
                val siteRules = callbacks.siteControlRules()
                if (siteRules.enabled && host.isNotEmpty() && !SiteControls.notificationsAllowed(host, siteRules)) {
                    view?.evaluateJavascript(SiteControls.DENY_NOTIFICATIONS_JS, null)
                }
            }

            override fun shouldInterceptRequest(
                view: WebView?,
                request: WebResourceRequest?
            ): WebResourceResponse? {
                val reqUrl = request?.url?.toString() ?: return null
                if (callbacks.isMobileDevToolsEnabled()) {
                    callbacks.onNetworkRequest(
                        tabId,
                        NetworkLogEntry(
                            url = reqUrl.take(500),
                            method = request.method ?: "GET",
                            isMainFrame = request.isForMainFrame
                        )
                    )
                }
                // Defense-in-depth: block file:// and content:// subresources from web content
                if (reqUrl.startsWith("file:", ignoreCase = true) || reqUrl.startsWith("content:", ignoreCase = true)) {
                    return emptyBlockedResponse()
                }
                // Ghost Tab fail-closed: block ALL network requests if Tor/proxy is not ready
                if (tabId in ghostTabIds && !callbacks.isGhostProxyReady()) {
                    return emptyBlockedResponse()
                }
                val isMain = request.isForMainFrame
                val pageUrl = tabCurrentUrls[tabId] ?: reqUrl

                if (!isMain && pageUrl.startsWith("https://") && reqUrl.startsWith("http://")) {
                    return emptyBlockedResponse()
                }

                val cat = adBlock.checkRequest(reqUrl, pageUrl, isMain)
                if (cat != null) {
                    mainHandler.post { callbacks.onResourceBlocked(tabId, cat) }
                    return emptyBlockedResponse()
                }
                return null
            }

            override fun onReceivedError(
                view: WebView?,
                request: WebResourceRequest?,
                error: WebResourceError?
            ) {
                super.onReceivedError(view, request, error)
                if (request?.isForMainFrame != true) return
                val failedUrl = request.url?.toString().orEmpty()
                val code = error?.errorCode ?: WebViewClient.ERROR_UNKNOWN
                if (!OfflineErrorPage.shouldShowCustomErrorPage(code, failedUrl)) return
                val desc = error?.description?.toString().orEmpty().ifBlank { "Network error" }
                val html = OfflineErrorPage.buildHtml(failedUrl, desc, code)
                view?.loadDataWithBaseURL(failedUrl, html, "text/html", "UTF-8", failedUrl)
            }

            override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
                val url = tabCurrentUrls[tabId] ?: view?.url.orEmpty()
                val title = view?.title.orEmpty()
                mainHandler.post {
                    activeViews.remove(tabId)?.let { dead ->
                        try {
                            (dead.parent as? ViewGroup)?.removeView(dead)
                            dead.destroy()
                        } catch (_: Throwable) {
                        }
                    }
                    docStartHandlers.remove(tabId)
                    hungRenderers.remove(tabId)
                    callbacks.onTabRendererCrashed(tabId, url, title)
                }
                // Return true so Android never crashes the whole MoonBrowser process!
                return true
            }
        }

        // Native zero-polling Android WebView hung-tab detection (no telemetry)
        try {
            if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_VIEW_RENDERER_CLIENT_BASIC_USAGE)) {
                WebViewCompat.setWebViewRenderProcessClient(wv, object : WebViewRenderProcessClient() {
                    override fun onRenderProcessUnresponsive(view: WebView, renderer: WebViewRenderProcess?) {
                        if (renderer != null) hungRenderers[tabId] = renderer
                        val url = tabCurrentUrls[tabId] ?: view.url.orEmpty()
                        val title = view.title.orEmpty()
                        mainHandler.post { callbacks.onTabUnresponsive(tabId, url, title) }
                    }

                    override fun onRenderProcessResponsive(view: WebView, renderer: WebViewRenderProcess?) {
                        hungRenderers.remove(tabId)
                        mainHandler.post { callbacks.onTabResponsive(tabId) }
                    }
                })
            }
        } catch (_: Throwable) {
        }

        wv.setDownloadListener { dlUrl, userAgent, contentDisposition, mimetype, _ ->
            try {
                // Only allow http/https downloads (block file://, content://, javascript:) and respect Ghost fail-closed
                if (!dlUrl.startsWith("http://", ignoreCase = true) && !dlUrl.startsWith("https://", ignoreCase = true)) {
                    return@setDownloadListener
                }
                if (tabId in ghostTabIds && !callbacks.isGhostProxyReady()) {
                    return@setDownloadListener
                }
                val rawName = URLUtil.guessFileName(dlUrl, contentDisposition, mimetype)
                val downloadsDir = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
                val filename = com.moonbrowser.android.storage.AtomicFiles.uniqueName(
                    downloadsDir,
                    sanitizeDownloadFilename(rawName)
                )
                val dm = appContext.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
                val req = DownloadManager.Request(Uri.parse(dlUrl)).apply {
                    setMimeType(mimetype)
                    addRequestHeader("User-Agent", userAgent)
                    setTitle(filename)
                    setDescription("Downloading via MoonBrowser")
                    setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                    setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, filename)
                }
                val id = dm.enqueue(req)
                callbacks.onDownloadStarted(id, filename, dlUrl, tabId)
            } catch (_: Exception) {
            }
        }

        activeViews[tabId] = wv

        val saved = savedBundles.remove(tabId)
        if (saved != null) {
            wv.restoreState(saved)
        } else if (url.isNotBlank() && url != "moon://newtab") {
            loadUrlChecked(tabId, wv, url)
        }
        return wv
    }

    fun navigate(tabId: String, url: String) {
        if (url == "moon://newtab") return
        val wv = activeViews[tabId] ?: return
        loadUrlChecked(tabId, wv, url)
    }

    private fun loadUrlChecked(tabId: String, wv: WebView, rawUrl: String) {
        if (isBlockedScheme(rawUrl)) return
        if (tabId in ghostTabIds && !callbacks.isGhostProxyReady()) return
        val url = if (adBlock.isActiveForUrl(rawUrl) && (rawUrl.startsWith("http://") || rawUrl.startsWith("https://"))) {
            PrivacyUtils.sanitizeNavigationUrl(
                rawUrl,
                callbacks.isTrackingParamStripEnabled(),
                callbacks.isAmpRedirectEnabled()
            )
        } else {
            rawUrl
        }
        if (url.startsWith("http://", ignoreCase = true) || url.startsWith("https://", ignoreCase = true)) {
            val sgHost = AdBlockEngine.extractHost(url)
            if (sgHost.isNotEmpty() && !callbacks.isSafeGuardHostAllowed(sgHost)) {
                val hit = safeGuard.checkNavigation(url)
                if (hit != null) {
                    callbacks.onSafeGuardBlocked(tabId, url, sgHost, hit)
                    return
                }
                if (url.startsWith("https://", ignoreCase = true)) {
                    scheduleRevocationCheckIfDirect(tabId, url)
                }
            }
        }
        if (url.startsWith("http://", ignoreCase = true) && callbacks.isHttpsOnlyEnabled()) {
            val host = AdBlockEngine.extractHost(url)
            if (!callbacks.isHttpHostAllowed(host)) {
                callbacks.onHttpsBlocked(tabId, url, host)
                return
            }
        }
        tabCurrentUrls[tabId] = url
        val isGhost = tabId in ghostTabIds
        if (isGhost) {
            wv.loadUrl(url, mapOf("Sec-GPC" to "1", "Accept-Language" to "en-US,en;q=0.9"))
        } else if (adBlock.isActiveForUrl(url)) {
            wv.loadUrl(url, mapOf("Sec-GPC" to "1"))
        } else {
            wv.loadUrl(url)
        }
    }

    private fun scheduleRevocationCheckIfDirect(tabId: String, url: String) {
        if (tabId in ghostTabIds || !callbacks.isDirectConnectionMode()) return
        val claim = safeGuard.claimRevocationCheck(url) ?: return
        val (revHost, revPort, revKey) = claim
        revocationExecutor.execute {
            val revoked = safeGuard.runRevocationCheckBlocking(revHost, revPort, revKey)
            if (revoked && !callbacks.isSafeGuardHostAllowed(revHost)) {
                val hit = SafeGuardHit(
                    kind = "revoked_cert",
                    title = "Certificate Revoked (Unsafe Connection)",
                    detail = "The TLS certificate for $revHost has been revoked by its Certificate Authority (verified via live OCSP/CRL check).",
                    code = "ERR_CERT_REVOKED"
                )
                mainHandler.post {
                    val wv = activeViews[tabId]
                    val curUrl = tabCurrentUrls[tabId] ?: wv?.url.orEmpty()
                    if (AdBlockEngine.extractHost(curUrl) == revHost || curUrl.isEmpty()) {
                        wv?.stopLoading()
                        wv?.loadUrl("about:blank")
                    }
                    callbacks.onSafeGuardBlocked(tabId, url, revHost, hit)
                }
            }
        }
    }

    fun goBack(tabId: String) { activeViews[tabId]?.let { if (it.canGoBack()) it.goBack() } }
    fun goForward(tabId: String) { activeViews[tabId]?.let { if (it.canGoForward()) it.goForward() } }
    fun reload(tabId: String) { activeViews[tabId]?.reload() }
    fun stop(tabId: String) { activeViews[tabId]?.stopLoading() }

    fun terminateHungRenderer(tabId: String) {
        try {
            hungRenderers.remove(tabId)?.terminate()
        } catch (_: Throwable) {
        }
        docStartHandlers.remove(tabId)?.remove()
        contextWrappers.remove(tabId)
        popupOpenerUrls.remove(tabId)
        tabCurrentUrls.remove(tabId)
        activeViews.remove(tabId)?.let { dead ->
            try {
                dead.stopLoading()
                dead.onPause()
                (dead.parent as? ViewGroup)?.removeView(dead)
                dead.destroy()
            } catch (_: Throwable) {
            }
        }
    }

    fun recreateTab(tabId: String, url: String, incognito: Boolean, isGhost: Boolean) {
        terminateHungRenderer(tabId)
        if (url.isNotBlank() && url != "moon://newtab") {
            getOrCreate(tabId, url, incognito, isGhost = isGhost)
        }
    }
    fun setZoom(tabId: String, zoomPercent: Int) { activeViews[tabId]?.settings?.textZoom = zoomPercent.coerceIn(50, 200) }
    /** Pause timers and drawing on every live tab except the one on screen. */
    fun pauseBackgroundTabs(activeTabId: String) {
        for ((id, wv) in activeViews) {
            if (id == activeTabId) {
                wv.onResume()
                try { wv.resumeTimers() } catch (_: Throwable) {}
            } else {
                wv.onPause()
            }
        }
    }

    fun pauseAllTimers() {
        for (wv in activeViews.values) {
            wv.onPause()
        }
        try {
            activeViews.values.firstOrNull()?.pauseTimers()
        } catch (_: Throwable) {
        }
    }

    /** Keeps a tab's WebView rendering and timers running (used only for opt-in background playback). */
    fun keepTabRunning(tabId: String) {
        activeViews[tabId]?.let {
            it.onResume()
            it.resumeTimers()
        }
    }

    /** Applies per-site JavaScript / autoplay choices. No-op (and no lookups) while the feature is OFF. */
    @SuppressLint("SetJavaScriptEnabled")
    private fun applySiteControls(s: android.webkit.WebSettings, pageUrl: String) {
        val rules = callbacks.siteControlRules()
        val host = SiteControls.hostOf(pageUrl)
        if (!rules.enabled) {
            // Feature switched OFF after a per-site block: restore the normal defaults.
            try {
                if (!s.javaScriptEnabled) s.javaScriptEnabled = true
                val g = callbacks.isAutoplayBlocked()
                if (s.mediaPlaybackRequiresUserGesture != g) s.mediaPlaybackRequiresUserGesture = g
                val fallbackZoom = if (host.isNotEmpty()) callbacks.getZoomForHost(host) else SiteControls.DEFAULT_ZOOM
                if (s.textZoom != fallbackZoom) s.textZoom = fallbackZoom
            } catch (_: Throwable) {
            }
            return
        }
        if (host.isEmpty()) return
        try {
            val js = SiteControls.jsEnabled(host, rules)
            if (s.javaScriptEnabled != js) s.javaScriptEnabled = js
            val gesture = SiteControls.autoplayRequiresGesture(host, callbacks.isAutoplayBlocked(), rules)
            if (s.mediaPlaybackRequiresUserGesture != gesture) s.mediaPlaybackRequiresUserGesture = gesture
            val zoom = SiteControls.zoomForHost(host, rules)
            if (s.textZoom != zoom) s.textZoom = zoom
        } catch (_: Throwable) {
        }
    }

    /** Runs [js] on [tabId] and delivers the JSON-encoded result on the main thread. */
    /** Re-applies per-site rules to every live tab (after settings / per-site changes). */
    fun reapplySiteControls(reloadAll: Boolean) {
        for ((tid, wv) in activeViews) {
            applySiteControls(wv.settings, tabCurrentUrls[tid] ?: wv.url.orEmpty())
            if (reloadAll) wv.reload()
        }
    }

    fun evaluateJsForResult(tabId: String, js: String, onResult: (String?) -> Unit) {
        val wv = activeViews[tabId]
        if (wv == null) {
            onResult(null)
            return
        }
        wv.evaluateJavascript(js) { res -> onResult(res) }
    }

    fun runJsOnTab(tabId: String, js: String) {
        activeViews[tabId]?.evaluateJavascript(js, null)
    }

    fun setForceDark(tabId: String, enable: Boolean) { activeViews[tabId]?.evaluateJavascript(BrowserScripts.buildForceDarkJs(enable), null) }
    fun setMuted(tabId: String, muted: Boolean) { activeViews[tabId]?.evaluateJavascript(BrowserScripts.buildMuteMediaJs(muted), null) }
    fun toggleReaderMode(tabId: String, theme: String = ReaderMode.THEME_DARK, fontSizeSp: Int = ReaderMode.DEFAULT_FONT_SP) { activeViews[tabId]?.evaluateJavascript(ReaderMode.buildToggleJs(theme, fontSizeSp), null) }
    fun getUserAgent(tabId: String): String? = activeViews[tabId]?.settings?.userAgentString
    fun findInPage(tabId: String, query: String) {
        val wv = activeViews[tabId] ?: return
        if (query.isBlank()) wv.clearMatches() else wv.findAllAsync(query)
    }
    fun findNext(tabId: String, forward: Boolean) { activeViews[tabId]?.findNext(forward) }
    fun clearFind(tabId: String) { activeViews[tabId]?.clearMatches() }

    fun printPage(tabId: String, activity: Activity) {
        val wv = activeViews[tabId] ?: return
        val pm = activity.getSystemService(Context.PRINT_SERVICE) as? PrintManager ?: return
        val jobName = "MoonBrowser - ${wv.title ?: "Page"}"
        val adapter = wv.createPrintDocumentAdapter(jobName)
        pm.print(jobName, adapter, PrintAttributes.Builder().build())
    }

    fun captureScreenshotToGallery(tabId: String, fullPage: Boolean): Boolean {
        val wv = activeViews[tabId] ?: return false
        return try {
            val width = wv.width.coerceAtLeast(1)
            val height = if (fullPage) {
                (wv.contentHeight * wv.scale).toInt().coerceIn(wv.height.coerceAtLeast(1), 8000)
            } else {
                wv.height.coerceAtLeast(1)
            }
            val bmp = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bmp)
            if (fullPage) {
                val oldY = wv.scrollY
                wv.scrollTo(0, 0)
                wv.draw(canvas)
                wv.scrollTo(0, oldY)
            } else {
                canvas.translate(0f, -wv.scrollY.toFloat())
                wv.draw(canvas)
            }
            val filename = "MoonBrowser_${System.currentTimeMillis()}.png"
            val values = ContentValues().apply {
                put(MediaStore.Images.Media.DISPLAY_NAME, filename)
                put(MediaStore.Images.Media.MIME_TYPE, "image/png")
                put(MediaStore.Images.Media.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/MoonBrowser")
            }
            val uri = appContext.contentResolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
                ?: return false
            appContext.contentResolver.openOutputStream(uri)?.use { out ->
                bmp.compress(Bitmap.CompressFormat.PNG, 100, out)
            }
            bmp.recycle()
            true
        } catch (_: Exception) {
            false
        }
    }

    fun autofill(tabId: String, username: String, password: String) {
        val js = BrowserScripts.buildAutofillJs(username, password)
        activeViews[tabId]?.evaluateJavascript(js, null)
    }

    fun sleepTab(tabId: String) {
        docStartHandlers.remove(tabId)?.remove()
        val wv = activeViews.remove(tabId) ?: return
        contextWrappers.remove(tabId)
        val bundle = Bundle()
        wv.saveState(bundle)
        savedBundles[tabId] = bundle
        (wv.parent as? ViewGroup)?.removeView(wv)
        wv.stopLoading()
        wv.onPause()
        wv.destroy()
    }

    fun destroyTab(
        tabId: String,
        wasIncognito: Boolean,
        anyIncognitoRemaining: Boolean,
        wasGhost: Boolean = false,
        anyGhostRemaining: Boolean = false,
        hasNormalTabs: Boolean = true
    ) {
        docStartHandlers.remove(tabId)?.remove()
        val trackedGhost = ghostTabIds.remove(tabId)
        val effectiveGhost = wasGhost || trackedGhost
        val effectiveIncognito = wasIncognito || effectiveGhost
        savedBundles.remove(tabId)
        tabCurrentUrls.remove(tabId)
        popupOpenerUrls.remove(tabId)
        hungRenderers.remove(tabId)
        contextWrappers.remove(tabId)
        activeViews.remove(tabId)?.let { wv ->
            (wv.parent as? ViewGroup)?.removeView(wv)
            wv.stopLoading()
            if (effectiveIncognito) {
                wv.clearCache(true)
                wv.clearHistory()
                wv.clearFormData()
            }
            wv.onPause()
            wv.destroy()
        }
        if (effectiveGhost && !anyGhostRemaining && ghostTabIds.isEmpty()) {
            clearIsolatedProfile("Ghost")
        }
        if (wasIncognito && !effectiveGhost && !anyIncognitoRemaining) {
            clearIsolatedProfile("Incognito")
        }
        fallbackPrivateTabIds.remove(tabId)
        normalTabIds.remove(tabId)
        if (fallbackPrivateCookiesDirty && fallbackPrivateTabIds.isEmpty()) {
            // Last fallback Private/Ghost tab closed: wipe the shared store (including persistent
            // private cookies) and restore the normal-tab cookies captured beforehand.
            endFallbackPrivateSession()
        }
    }

    private fun beginFallbackPrivateSession(tabId: String) {
        // While a wipe+restore is pending, the previous snapshot is kept for the next cleanup.
        if (fallbackPrivateTabIds.isEmpty() && !fallbackPrivateCookiesDirty && !fallbackCookieCleanupPending) {
            snapshotNormalCookies()
        }
        fallbackPrivateTabIds.add(tabId)
        fallbackPrivateCookiesDirty = true
    }

    private fun snapshotNormalCookies() {
        normalCookieSnapshot.clear()
        try {
            val cm = CookieManager.getInstance()
            for (id in normalTabIds) {
                val urls = listOfNotNull(tabCurrentUrls[id], activeViews[id]?.url).distinct()
                for (u in urls) {
                    if (!(u.startsWith("http://") || u.startsWith("https://"))) continue
                    val c = cm.getCookie(u)
                    if (!c.isNullOrBlank()) normalCookieSnapshot[u] = c
                }
            }
        } catch (_: Exception) {
        }
    }

    private fun endFallbackPrivateSession() {
        val snapshot = HashMap(normalCookieSnapshot)
        fallbackCookieCleanupPending = true
        fallbackPrivateCookiesDirty = true
        try {
            CookieManager.getInstance().removeAllCookies {
                finishFallbackPrivateCleanup(snapshot)
            }
        } catch (_: Exception) {
            finishFallbackPrivateCleanup(snapshot)
        }
    }

    @Synchronized
    private fun finishFallbackPrivateCleanup(snapshot: Map<String, String>) {
        try {
            val cm = CookieManager.getInstance()
            for ((u, header) in snapshot) {
                for (part in header.split(';')) {
                    val cookie = part.trim()
                    if (cookie.isNotEmpty()) cm.setCookie(u, cookie)
                }
            }
            cm.flush()
        } catch (_: Exception) {
        }
        fallbackCookieCleanupPending = false
        if (fallbackPrivateTabIds.isEmpty()) {
            // No new fallback Private/Ghost tab opened meanwhile: session fully cleaned.
            normalCookieSnapshot.clear()
            fallbackPrivateCookiesDirty = false
        } else {
            // A new fallback private session started during cleanup: keep the original normal
            // snapshot and wipe+restore again when that session's last tab closes.
            normalCookieSnapshot.clear()
            normalCookieSnapshot.putAll(snapshot)
            fallbackPrivateCookiesDirty = true
        }
    }

    private fun purgeFallbackPrivateCookies() {
        if (!fallbackPrivateCookiesDirty) return
        try {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
        } catch (_: Exception) {
        }
        fallbackPrivateCookiesDirty = false
    }

    private fun clearIsolatedProfile(profileName: String) {
        try {
            if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
                ProfileStore.getInstance().deleteProfile(profileName)
                return
            }
        } catch (_: Exception) {
        }
        // Only clear global WebStorage if no normal tabs are active so normal tabs are never wiped.
        if (activeViews.isEmpty()) {
            try {
                WebStorage.getInstance().deleteAllData()
            } catch (_: Exception) {
            }
        }
    }

    fun destroyAll() {
        for (h in docStartHandlers.values) h.remove()
        docStartHandlers.clear()
        for (wv in activeViews.values) {
            (wv.parent as? ViewGroup)?.removeView(wv)
            wv.stopLoading()
            wv.onPause()
            wv.destroy()
        }
        activeViews.clear()
        if (fallbackPrivateCookiesDirty) { fallbackPrivateTabIds.clear(); endFallbackPrivateSession() }
        contextWrappers.clear()
        savedBundles.clear()
        ghostTabIds.clear()
        tabCurrentUrls.clear()
        popupOpenerUrls.clear()
        hungRenderers.clear()
    }

    private fun emptyBlockedResponse(): WebResourceResponse =
        WebResourceResponse("text/plain", "utf-8", ByteArrayInputStream(ByteArray(0)))
}


/**
 * High-contrast dark-mode offline/network error page for main-frame load failures.
 * Prevents unreadable dark text on dark backgrounds when the device is offline.
 */
object OfflineErrorPage {
    fun shouldShowCustomErrorPage(errorCode: Int, url: String?): Boolean {
        val u = url?.trim().orEmpty()
        if (u.isEmpty()) return false
        val lower = u.lowercase()
        if (!lower.startsWith("http://") && !lower.startsWith("https://")) return false
        // Skip unsupported scheme errors (handled by external intent / LinkGuard)
        if (errorCode == WebViewClient.ERROR_UNSUPPORTED_SCHEME) return false
        return true
    }

    fun escapeHtml(text: String): String = buildString(text.length) {
        for (ch in text) {
            when (ch) {
                '&' -> append("&amp;")
                '<' -> append("&lt;")
                '>' -> append("&gt;")
                '"' -> append("&quot;")
                '\'' -> append("&#39;")
                else -> append(ch)
            }
        }
    }

    fun buildHtml(failedUrl: String, errorDescription: String, errorCode: Int): String {
        val host = SiteControls.hostOf(failedUrl).ifEmpty { failedUrl }
        val safeHost = escapeHtml(host)
        val safeUrl = escapeHtml(failedUrl)
        val safeDesc = escapeHtml(errorDescription.ifBlank { "Unable to reach this page" })
        return """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="dark">
<title>Page unavailable</title>
<style>
  html,body{margin:0;padding:0;min-height:100vh;background:#121318;color:#EAECEF;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;display:flex;align-items:center;justify-content:center;}
  .card{max-width:420px;width:calc(100% - 40px);padding:24px;border-radius:16px;background:#1B1D26;border:1px solid #2D3142;box-sizing:border-box;}
  h1{margin:0 0 8px 0;font-size:20px;font-weight:700;color:#EAECEF;}
  .host{font-size:14px;font-weight:600;color:#A8B3FF;word-break:break-all;margin-bottom:10px;}
  .desc{font-size:13px;line-height:1.5;color:#B8BECB;margin:0 0 18px 0;word-break:break-word;}
  .code{font-size:11px;color:#8890A4;margin-bottom:16px;}
  button{width:100%;padding:12px 16px;border:0;border-radius:10px;background:#7C8CFF;color:#0E1016;font-size:14px;font-weight:700;cursor:pointer;}
  button:active{opacity:0.85;}
</style>
</head>
<body>
  <main class="card">
    <h1>Page unavailable</h1>
    <div class="host">$safeHost</div>
    <p class="desc">$safeDesc</p>
    <div class="code">Error $errorCode · $safeUrl</div>
    <button type="button" onclick="window.location.reload()">Retry</button>
  </main>
</body>
</html>"""
    }
}
