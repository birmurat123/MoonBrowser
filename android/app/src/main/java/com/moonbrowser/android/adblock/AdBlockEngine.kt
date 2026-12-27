package com.moonbrowser.android.adblock

import com.moonbrowser.android.model.AdBlockMeta
import com.moonbrowser.android.privacy.BlockCategory
import com.moonbrowser.android.privacy.PrivacyUtils
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.net.URI
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write

enum class FilterCategory {
    CORE,
    ANNOYANCES,
    EASY_PRIVACY,
    PRIVACY_AND_MALWARE,
    COOKIE_BANNERS
}

data class FilterSource(
    val filename: String,
    val url: String,
    val category: FilterCategory = FilterCategory.CORE
)

/**
 * Fast native Kotlin uBlock Origin / EasyList / EasyPrivacy / AdGuard / URLhaus / EasyList Cookie
 * blocker engine for Android WebView.
 */
class AdBlockEngine(
    private val listsDir: File?,
    initialEnabled: Boolean = true,
    initialAnnoyances: Boolean = true,
    initialEasyPrivacy: Boolean = true,
    initialPrivacyLists: Boolean = true,
    initialCookieBanners: Boolean = true,
    initialDisabledDomains: Set<String> = emptySet()
) {
    companion object {
        val SOURCES = listOf(
            FilterSource("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
            FilterSource("ublock-filters.txt", "https://ublockorigin.github.io/uAssets/filters/filters.txt"),
            FilterSource("ublock-quick-fixes.txt", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt"),
            FilterSource("ublock-unbreak.txt", "https://ublockorigin.github.io/uAssets/filters/unbreak.txt"),
            FilterSource(
                "peter-lowe.txt",
                "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext"
            ),
            FilterSource(
                "easyprivacy.txt",
                "https://easylist.to/easylist/easyprivacy.txt",
                category = FilterCategory.EASY_PRIVACY
            ),
            FilterSource(
                "ublock-privacy.txt",
                "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
                category = FilterCategory.PRIVACY_AND_MALWARE
            ),
            FilterSource(
                "adguard-tracking-servers.txt",
                "https://raw.githubusercontent.com/AdguardTeam/AdguardFilters/master/SpywareFilter/sections/tracking_servers.txt",
                category = FilterCategory.PRIVACY_AND_MALWARE
            ),
            FilterSource(
                "adguard-tracking-firstparty.txt",
                "https://raw.githubusercontent.com/AdguardTeam/AdguardFilters/master/SpywareFilter/sections/tracking_servers_firstparty.txt",
                category = FilterCategory.PRIVACY_AND_MALWARE
            ),
            FilterSource(
                "adguard-tracking-url.txt",
                "https://raw.githubusercontent.com/AdguardTeam/AdguardFilters/master/SpywareFilter/sections/general_url.txt",
                category = FilterCategory.PRIVACY_AND_MALWARE
            ),
            FilterSource(
                "urlhaus-malware-domains.txt",
                "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-domains-online.txt",
                category = FilterCategory.PRIVACY_AND_MALWARE
            ),
            FilterSource(
                "ublock-annoyances.txt",
                "https://ublockorigin.github.io/uAssets/filters/annoyances-others.txt",
                category = FilterCategory.ANNOYANCES
            ),
            FilterSource(
                "ublock-cookies.txt",
                "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt",
                category = FilterCategory.COOKIE_BANNERS
            ),
            FilterSource(
                "easylist-cookie.txt",
                "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
                category = FilterCategory.COOKIE_BANNERS
            )
        )

        val BUNDLED_STARTER_RULES = """
            ! MoonBrowser v1.1 Android starter rules (Ads + Trackers + Fingerprinters + Cookie Banners + Promos)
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
            ! Trackers & Analytics
            ||google-analytics.com^
            ||analytics.google.com^
            ||googletagmanager.com^
            ||connect.facebook.net^${'$'}third-party
            ||pixel.facebook.com^
            ||analytics.tiktok.com^
            ||ads-api.tiktok.com^
            ||ads-sg.tiktok.com^
            ||analytics-sg.tiktok.com^
            ||business-api.tiktok.com^
            ||ads.tiktok.com^${'$'}third-party
            ||log.byteoversea.com^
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
            ||adtech.yahooinc.com^
            ||udcm.yahoo.com^
            ||log.fc.yahoo.com^
            ||gemini.yahoo.com^
            ||appmetrica.yandex.ru^
            ||metrika.yandex.ru^
            ||offerwall.yandex.net^
            ||auction.unityads.unity3d.com^
            ||webview.unityads.unity3d.com^
            ||config.unityads.unity3d.com^
            ||iot-eu-logser.realme.com^
            ||iot-logser.realme.com^
            ||bdapi-ads.realmemobile.com^
            ||bdapi-in-ads.realmemobile.com^
            ||api.ad.xiaomi.com^
            ||data.mistat.xiaomi.com^
            ||data.mistat.india.xiaomi.com^
            ||data.mistat.rus.xiaomi.com^
            ||tracking.rus.miui.com^
            ||adsfs.oppomobile.com^
            ||adx.ads.oppomobile.com^
            ||ck.ads.oppomobile.com^
            ||data.ads.oppomobile.com^
            ||grs.hicloud.com^
            ||iadsdk.apple.com^
            ||books-analytics-events.apple.com^
            ||weather-analytics-events.apple.com^
            ||notes-analytics-events.apple.com^
            ||steadfastsystem.com^
            /js/widget/ads.js
            /js/pagead.js
            ||ads-twitter.com^
            ||analytics.twitter.com^
            ||bat.bing.com^
            ||clarity.ms^
            ||hotjar.com^
            ||hotjar.io^
            ||mixpanel.com^
            ||api.segment.io^
            ||cdn.segment.com^
            ||api.amplitude.com^
            ||heapanalytics.com^
            ||fullstory.com^
            ||mouseflow.com^
            ||crazyegg.com^
            ||luckyorange.com^
            ||chartbeat.com^
            ||parsely.com^
            ||omtrdc.net^
            ||2o7.net^
            ||demdex.net^
            ||hs-analytics.net^
            ||mktoresp.com^
            ||pardot.com^
            ||mc.yandex.ru^
            ||eulerian.net^
            ||at-o.net^
            ||branch.io^
            ||adjust.com^
            ||appsflyer.com^
            ||nr-data.net^
            ||browser.sentry-cdn.com^
            ! Fingerprinting scripts
            ||fpcdn.io^
            ||fpnpmcdn.net^
            ||online-metrix.net^
            ||siftscience.com^
            ||id5-sync.com^
            ||rlcdn.com^
            ||pippio.com^
            ||tapad.com^
            /fingerprintjs
            /fpjs.
            /clientjs.
            /evercookie
            ! Cookie banners / CMP
            ||consent.cookiebot.com^
            ||consentcdn.cookiebot.com^
            ||geolocation.onetrust.com^
            ||consent.trustarc.com^
            ||sdk.privacy-center.org^
            ||app.usercentrics.eu^
            ||cmp.osano.com^
            ||cdn-cookieyes.com^
            ||cdn.consentmanager.net^
            ||fundingchoicesmessages.google.com^
            ! Generic Ad / Tracker Paths
            /pagead/js/adsbygoogle.js
            /ads/banner.js
            /adserver/
            /ad-banner.
            /advertisement.js
            /tracking-pixel.gif
            /tracker/collect.js
            /analytics/beacon.js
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
            ##ytm-promoted-sparkles-web-renderer
            ##ytd-ad-slot-renderer
            ##ad-slot-renderer
            ###onetrust-banner-sdk
            ###CybotCookiebotDialog
            ###didomi-host
            ###qc-cmp2-container
            ##.osano-cm-window
            ###cookie-banner
            ###cookie-consent
            ##.cookie-banner
            ##.cc-window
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
        """.trimIndent()

        private val TOKEN_REGEX = Regex("[a-z0-9]{4,}")
        private val PURE_DOMAIN_RULE = Regex("^\\|\\|([a-z0-9.-]+)\\^?$")

        fun extractHost(url: String): String {
            extractHostFast(url)?.let { return it }
            return try {
                URI(url).host?.lowercase()?.removePrefix("www.") ?: ""
            } catch (_: Exception) {
                ""
            }
        }

        private fun extractHostFast(url: String): String? {
            val lower = url
            val rest = when {
                lower.startsWith("https://", ignoreCase = true) -> lower.substring(8)
                lower.startsWith("http://", ignoreCase = true) -> lower.substring(7)
                else -> return null
            }
            val authority = rest.substringBefore('/').substringBefore('?').substringBefore('#')
            if (authority.isEmpty() || authority.contains('@') || authority.startsWith("[")) return null
            val host = authority.substringBefore(':')
            if (host.isEmpty() || host.any { !(it.isLetterOrDigit() || it == '.' || it == '-') }) return null
            return host.lowercase().removePrefix("www.")
        }
    }

    private data class PatternRule(
        val pattern: String,
        val isException: Boolean,
        val thirdPartyOnly: Boolean,
        val firstPartyOnly: Boolean,
        val domains: Set<String>?,
        val excludedDomains: Set<String>?,
        val domainAnchor: String?
    )

    private class CompiledIndex {
        val blockedHosts = HashSet<String>(16384)
        val allowedHosts = HashSet<String>(1024)
        val tokenRules = HashMap<String, ArrayList<PatternRule>>(8192)
        val exceptionTokenRules = HashMap<String, ArrayList<PatternRule>>(2048)
        val genericCosmetic = LinkedHashSet<String>(256)
        val domainCosmetic = HashMap<String, ArrayList<String>>(2048)
        val entityCosmetic = HashMap<String, ArrayList<String>>(64)
        val domainCosmeticExceptions = HashMap<String, HashSet<String>>(256)
        var totalRules = 0
    }

    private val lock = ReentrantReadWriteLock()
    private var index = CompiledIndex()
    @Volatile var enabled: Boolean = initialEnabled
    @Volatile var annoyancesEnabled: Boolean = initialAnnoyances
    @Volatile var easyPrivacyEnabled: Boolean = initialEasyPrivacy
    @Volatile var privacyListsEnabled: Boolean = initialPrivacyLists
    @Volatile var cookieBannersEnabled: Boolean = initialCookieBanners
    private val disabledDomains = HashSet<String>(initialDisabledDomains.map { it.lowercase() })
    @Volatile var meta: AdBlockMeta = AdBlockMeta()

    init {
        // Instant cold start (<2 ms): load only bundled starter rules synchronously;
        // full 14 disk filter lists are hydrated asynchronously off the UI thread!
        loadStarterOnly()
    }

    private fun loadStarterOnly() {
        val compiled = CompiledIndex()
        parseLines(BUNDLED_STARTER_RULES.lineSequence(), compiled)
        val lastUpdated = listsDir?.let { File(it, "last_updated.txt") }
            ?.takeIf { it.exists() }
            ?.readText()?.trim()?.toLongOrNull() ?: 0L
        lock.write {
            index = compiled
            meta = AdBlockMeta(
                lastUpdatedEpochSec = lastUpdated,
                totalRules = compiled.totalRules,
                loadedLists = listOf("bundled-starter")
            )
        }
    }

    private fun isSourceEnabled(src: FilterSource): Boolean = when (src.category) {
        FilterCategory.CORE -> true
        FilterCategory.ANNOYANCES -> annoyancesEnabled
        FilterCategory.EASY_PRIVACY -> easyPrivacyEnabled
        FilterCategory.PRIVACY_AND_MALWARE -> privacyListsEnabled
        FilterCategory.COOKIE_BANNERS -> cookieBannersEnabled
    }

    fun isDomainDisabled(host: String): Boolean = lock.read {
        disabledDomains.contains(host.lowercase().removePrefix("www."))
    }

    fun isActiveForUrl(pageUrl: String): Boolean {
        if (!enabled) return false
        val host = extractHost(pageUrl)
        if (host.isEmpty()) return true
        return !isDomainDisabled(host)
    }

    fun toggleDomain(host: String): Boolean = lock.write {
        val norm = host.lowercase().removePrefix("www.")
        if (disabledDomains.contains(norm)) {
            disabledDomains.remove(norm)
            true
        } else {
            disabledDomains.add(norm)
            false
        }
    }

    fun disabledDomainsSnapshot(): Set<String> = lock.read { disabledDomains.toSet() }

    fun replaceDisabledDomains(domains: Set<String>) = lock.write {
        disabledDomains.clear()
        for (d in domains) disabledDomains.add(d.lowercase().removePrefix("www."))
    }

    fun updateCategoryFlags(
        annoyances: Boolean,
        easyPrivacy: Boolean,
        privacyLists: Boolean,
        cookieBanners: Boolean
    ): Boolean {
        val changed = annoyancesEnabled != annoyances ||
            easyPrivacyEnabled != easyPrivacy ||
            privacyListsEnabled != privacyLists ||
            cookieBannersEnabled != cookieBanners
        if (changed) {
            annoyancesEnabled = annoyances
            easyPrivacyEnabled = easyPrivacy
            privacyListsEnabled = privacyLists
            cookieBannersEnabled = cookieBanners
            reloadFromDisk()
        }
        return changed
    }

    fun hasMissingEnabledLists(): Boolean {
        val dir = listsDir ?: return false
        for (src in SOURCES) {
            if (!isSourceEnabled(src)) continue
            val f = File(dir, src.filename)
            if (!f.exists() || f.length() <= 100) return true
        }
        return false
    }

    fun needsDailyUpdate(): Boolean {
        val now = System.currentTimeMillis() / 1000L
        if (meta.lastUpdatedEpochSec == 0L || (now - meta.lastUpdatedEpochSec) >= 86400L) return true
        return hasMissingEnabledLists()
    }

    fun reloadFromDisk() {
        val compiled = CompiledIndex()
        val loaded = mutableListOf("bundled-starter")
        parseLines(BUNDLED_STARTER_RULES.lineSequence(), compiled)

        if (listsDir != null && listsDir.exists()) {
            for (src in SOURCES) {
                if (!isSourceEnabled(src)) continue
                val f = File(listsDir, src.filename)
                if (f.exists() && f.length() > 100) {
                    try {
                        f.useLines { seq ->
                            val normalized = if (src.filename == "urlhaus-malware-domains.txt") {
                                seq.map { it.trim() }
                                    .filter { it.isNotEmpty() && !it.startsWith("#") && !it.startsWith("!") }
                                    .map { if (it.startsWith("||")) it else "||$it^" }
                            } else {
                                seq
                            }
                            parseLines(normalized, compiled)
                        }
                        loaded.add(src.filename)
                    } catch (_: Exception) {
                    }
                }
            }
        }

        val lastUpdated = listsDir?.let { File(it, "last_updated.txt") }
            ?.takeIf { it.exists() }
            ?.readText()?.trim()?.toLongOrNull() ?: 0L

        lock.write {
            index = compiled
            meta = AdBlockMeta(
                lastUpdatedEpochSec = lastUpdated,
                totalRules = compiled.totalRules,
                loadedLists = loaded
            )
        }
    }

    suspend fun updateListsOnline(): AdBlockMeta = withContext(Dispatchers.IO) {
        val dir = listsDir ?: return@withContext meta
        if (!dir.exists()) dir.mkdirs()

        val client = OkHttpClient.Builder()
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(25, TimeUnit.SECONDS)
            .build()

        var anyOk = false
        for (src in SOURCES) {
            if (!isSourceEnabled(src)) continue
            try {
                val req = Request.Builder()
                    .url(src.url)
                    .header("User-Agent", "MoonBrowser/1.1 (Android)")
                    .build()
                client.newCall(req).execute().use { resp ->
                    if (resp.isSuccessful) {
                        val body = resp.body?.string()
                        if (body != null && body.length > 200) {
                            com.moonbrowser.android.storage.AtomicFiles.writeText(File(dir, src.filename), body)
                            anyOk = true
                        }
                    }
                }
            } catch (_: Exception) {
            }
        }

        if (anyOk) {
            val now = System.currentTimeMillis() / 1000L
            File(dir, "last_updated.txt").writeText(now.toString())
        }
        reloadFromDisk()
        meta
    }

    fun checkRequest(requestUrl: String, pageUrl: String, isMainFrame: Boolean): BlockCategory? {
        if (!shouldBlock(requestUrl, pageUrl, isMainFrame)) return null
        return PrivacyUtils.classifyBlocked(requestUrl)
    }

    fun shouldBlock(requestUrl: String, pageUrl: String, isMainFrame: Boolean): Boolean {
        if (isMainFrame || !isActiveForUrl(pageUrl)) return false
        val lowerUrl = requestUrl.lowercase()
        val reqHost = extractHost(lowerUrl)
        val pageHost = extractHost(pageUrl)
        val isThirdParty = pageHost.isNotEmpty() && reqHost.isNotEmpty() && !isSameSite(reqHost, pageHost)

        return lock.read {
            if (reqHost.isNotEmpty() && matchesHostSet(reqHost, index.allowedHosts)) {
                return@read false
            }

            val tokens = extractTokens(lowerUrl)
            for (tok in tokens) {
                val exList = index.exceptionTokenRules[tok] ?: continue
                for (rule in exList) {
                    if (matchesPatternRule(rule, lowerUrl, reqHost, pageHost, isThirdParty)) {
                        return@read false
                    }
                }
            }

            if (reqHost.isNotEmpty() && matchesHostSet(reqHost, index.blockedHosts)) {
                return@read true
            }

            for (tok in tokens) {
                val list = index.tokenRules[tok] ?: continue
                for (rule in list) {
                    if (matchesPatternRule(rule, lowerUrl, reqHost, pageHost, isThirdParty)) {
                        return@read true
                    }
                }
            }
            false
        }
    }

    fun cosmeticSelectorsForUrl(pageUrl: String): List<String> {
        if (!isActiveForUrl(pageUrl)) return emptyList()
        val host = extractHost(pageUrl)
        return lock.read {
            val exceptions = HashSet<String>()
            if (host.isNotEmpty()) {
                forEachSubdomain(host) { sub ->
                    index.domainCosmeticExceptions[sub]?.let { exceptions.addAll(it) }
                }
            }
            val result = LinkedHashSet<String>()
            if (host.isNotEmpty()) {
                forEachSubdomain(host) { sub ->
                    index.domainCosmetic[sub]?.forEach { sel ->
                        if (!exceptions.contains(sel)) result.add(sel)
                    }
                }
                extractEntityName(host)?.let { entity ->
                    index.entityCosmetic[entity]?.forEach { sel ->
                        if (!exceptions.contains(sel)) result.add(sel)
                    }
                }
            }
            for (sel in index.genericCosmetic) {
                if (!exceptions.contains(sel)) result.add(sel)
            }
            result.take(450)
        }
    }

    private fun extractEntityName(host: String): String? {
        val parts = host.split('.')
        if (parts.size < 2) return null
        val tld = parts.last()
        val secondLast = parts[parts.size - 2]
        val isTwoPartSuffix = parts.size >= 3 &&
            tld.length == 2 &&
            secondLast in setOf("co", "com", "org", "net", "ac", "ne", "or", "go", "gov", "edu")
        val entityIdx = if (isTwoPartSuffix) parts.size - 3 else parts.size - 2
        return parts.getOrNull(entityIdx)?.takeIf { it.isNotEmpty() }
    }

    private fun isUnsupportedCssSelector(selector: String): Boolean {
        return selector.contains(":has(") ||
            selector.contains(":-abp-") ||
            selector.contains(":style(") ||
            selector.contains(":has-text(") ||
            selector.contains(":upward(") ||
            selector.contains(":xpath(") ||
            selector.contains(":matches-css(") ||
            selector.contains(":remove(") ||
            selector.contains(":min-text-length(") ||
            selector.contains(":watch-attr(")
    }

    private fun parseLines(lines: Sequence<String>, out: CompiledIndex) {
        for (raw in lines) {
            val line = raw.trim()
            if (line.isEmpty() || line.startsWith("!") || line.startsWith("[")) continue
            out.totalRules++

            val cosIdx = line.indexOf("##")
            if (cosIdx >= 0 && !line.contains("#?#") && !line.contains("##+js")) {
                val domainPart = line.substring(0, cosIdx).trim()
                val selector = line.substring(cosIdx + 2).trim()
                if (selector.isEmpty() || isUnsupportedCssSelector(selector)) continue
                if (domainPart.isEmpty()) {
                    if (out.genericCosmetic.size < 280) out.genericCosmetic.add(selector)
                } else {
                    for (d in domainPart.split(',')) {
                        val clean = d.trim().lowercase().removePrefix("www.")
                        if (clean.startsWith("~") || clean.isEmpty()) continue
                        if (clean.endsWith(".*")) {
                            val entity = clean.removeSuffix(".*").substringAfterLast('.')
                            if (entity.isNotEmpty()) {
                                out.entityCosmetic.getOrPut(entity) { ArrayList() }.add(selector)
                            }
                        } else {
                            out.domainCosmetic.getOrPut(clean) { ArrayList() }.add(selector)
                        }
                    }
                }
                continue
            }

            val cosExIdx = line.indexOf("#@#")
            if (cosExIdx >= 0) {
                val domainPart = line.substring(0, cosExIdx).trim()
                val selector = line.substring(cosExIdx + 3).trim()
                if (domainPart.isNotEmpty() && selector.isNotEmpty()) {
                    for (d in domainPart.split(',')) {
                        val clean = d.trim().lowercase().removePrefix("www.")
                        if (clean.isNotEmpty()) {
                            out.domainCosmeticExceptions.getOrPut(clean) { HashSet() }.add(selector)
                        }
                    }
                }
                continue
            }

            if (line.contains("#@#") || line.contains("#?#") || line.contains("##")) continue

            val isException = line.startsWith("@@")
            val body = if (isException) line.substring(2) else line
            val dollarIdx = body.lastIndexOf('$')
            val patternPart: String
            val optionsPart: String
            if (dollarIdx > 0) {
                patternPart = body.substring(0, dollarIdx).lowercase()
                optionsPart = body.substring(dollarIdx + 1).lowercase()
            } else {
                patternPart = body.lowercase()
                optionsPart = ""
            }

            if (patternPart.length < 4 || (patternPart.startsWith("/") && patternPart.endsWith("/") && patternPart.length > 2)) {
                continue
            }

            if (optionsPart.isEmpty()) {
                val m = PURE_DOMAIN_RULE.matchEntire(patternPart)
                if (m != null) {
                    val host = m.groupValues[1].removePrefix("www.")
                    if (host.contains('.')) {
                        if (isException) out.allowedHosts.add(host) else out.blockedHosts.add(host)
                        continue
                    }
                }
            }

            var thirdPartyOnly = false
            var firstPartyOnly = false
            var domains: MutableSet<String>? = null
            var excludedDomains: MutableSet<String>? = null
            var skipRule = false

            if (optionsPart.isNotEmpty()) {
                for (opt in optionsPart.split(',')) {
                    when {
                        opt == "third-party" || opt == "3p" -> thirdPartyOnly = true
                        opt == "~third-party" || opt == "first-party" || opt == "1p" -> firstPartyOnly = true
                        opt == "document" ||
                            opt == "elemhide" ||
                            opt == "generichide" ||
                            opt == "genericblock" ||
                            opt == "badfilter" ||
                            opt == "popup" ||
                            opt == "popunder" ||
                            opt == "strict1p" ||
                            opt == "strict3p" ||
                            opt.startsWith("csp") ||
                            opt.startsWith("permissions") ||
                            opt.startsWith("replace") ||
                            opt.startsWith("header") ||
                            opt.startsWith("responseheader") ||
                            opt.startsWith("denyallow") ||
                            opt.startsWith("uritransform") ||
                            opt.startsWith("redirect") ||
                            opt.startsWith("removeparam") -> {
                            skipRule = true
                        }
                        opt.startsWith("domain=") -> {
                            val dList = opt.substring(7).split('|')
                            for (d in dList) {
                                if (d.startsWith("~")) {
                                    if (excludedDomains == null) excludedDomains = HashSet()
                                    excludedDomains.add(d.substring(1).removePrefix("www."))
                                } else if (d.isNotEmpty()) {
                                    if (domains == null) domains = HashSet()
                                    domains.add(d.removePrefix("www."))
                                }
                            }
                        }
                    }
                }
            }
            if (skipRule) continue

            var domainAnchor: String? = null
            var cleanPattern = patternPart
            if (cleanPattern.startsWith("||")) {
                cleanPattern = cleanPattern.substring(2)
                val sepIdx = cleanPattern.indexOfFirst { it == '/' || it == '^' || it == '*' }
                if (sepIdx > 0) {
                    val cand = cleanPattern.substring(0, sepIdx).removePrefix("www.")
                    if (cand.contains('.') && !cand.endsWith('.')) domainAnchor = cand
                }
            }
            cleanPattern = cleanPattern.trimEnd('^').trimStart('|')
            if (cleanPattern.length < 4) continue

            val bestToken = TOKEN_REGEX.findAll(cleanPattern)
                .map { it.value }
                .filter { it != "http" && it != "https" && it != "html" && it != "json" }
                .maxByOrNull { it.length }
                ?: continue

            val rule = PatternRule(
                pattern = cleanPattern,
                isException = isException,
                thirdPartyOnly = thirdPartyOnly,
                firstPartyOnly = firstPartyOnly,
                domains = domains,
                excludedDomains = excludedDomains,
                domainAnchor = domainAnchor
            )
            val map = if (isException) out.exceptionTokenRules else out.tokenRules
            map.getOrPut(bestToken) { ArrayList() }.add(rule)
        }
    }

    private fun matchesPatternRule(
        rule: PatternRule,
        lowerUrl: String,
        reqHost: String,
        pageHost: String,
        isThirdParty: Boolean
    ): Boolean {
        if (rule.thirdPartyOnly && !isThirdParty) return false
        if (rule.firstPartyOnly && isThirdParty) return false
        if (rule.domainAnchor != null) {
            if (reqHost.isEmpty() || !(reqHost == rule.domainAnchor || reqHost.endsWith(".${rule.domainAnchor}"))) {
                return false
            }
        }
        if (rule.domains != null) {
            if (pageHost.isEmpty() || !matchesHostSet(pageHost, rule.domains)) return false
        }
        if (rule.excludedDomains != null && pageHost.isNotEmpty()) {
            if (matchesHostSet(pageHost, rule.excludedDomains)) return false
        }
        if (!rule.pattern.contains('*') && !rule.pattern.contains('^')) {
            return lowerUrl.contains(rule.pattern)
        }
        val parts = rule.pattern.split('*', '^').filter { it.isNotEmpty() }
        var cursor = 0
        for (p in parts) {
            val idx = lowerUrl.indexOf(p, cursor)
            if (idx < 0) return false
            cursor = idx + p.length
        }
        return true
    }

    private fun extractTokens(lowerUrl: String): Set<String> {
        val set = HashSet<String>()
        for (m in TOKEN_REGEX.findAll(lowerUrl)) set.add(m.value)
        return set
    }

    private fun matchesHostSet(host: String, set: Set<String>): Boolean {
        var matched = false
        forEachSubdomain(host) { sub -> if (set.contains(sub)) matched = true }
        return matched
    }

    private inline fun forEachSubdomain(host: String, action: (String) -> Unit) {
        var cur = host
        while (cur.isNotEmpty()) {
            action(cur)
            val dot = cur.indexOf('.')
            if (dot < 0) break
            cur = cur.substring(dot + 1)
        }
    }

    private fun isSameSite(a: String, b: String): Boolean {
        if (a == b) return true
        val aParts = a.split('.')
        val bParts = b.split('.')
        if (aParts.size < 2 || bParts.size < 2) return false
        val aBase = "${aParts[aParts.size - 2]}.${aParts.last()}"
        val bBase = "${bParts[bParts.size - 2]}.${bParts.last()}"
        return aBase == bBase
    }
}
