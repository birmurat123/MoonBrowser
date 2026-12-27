package com.moonbrowser.android

import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.storage.BrowserStore
import com.moonbrowser.android.ui.ToolbarConfig
import com.moonbrowser.android.web.BackgroundPlayback
import com.moonbrowser.android.web.BrowserScripts
import com.moonbrowser.android.web.LinkGuard
import com.moonbrowser.android.web.SmartForceDark
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.nio.file.Files

class WaveOneFeaturesTest {

    private fun tempDir(): File = Files.createTempDirectory("mb-wave1-test").toFile()

    private fun writeState(dir: File, json: String) {
        File(dir, "browser_state.json").writeText(json)
    }

    @Test
    fun newFeaturesAreOffByDefault() {
        val s = BrowserSettings()
        assertFalse(s.backgroundPlaybackEnabled)
        assertFalse(s.keepLinksInBrowser)
        assertFalse(s.hideOpenInAppBanners)
        assertFalse(s.bottomToolbarEnabled)
        assertEquals(ToolbarConfig.DEFAULT, s.toolbarButtons)
    }

    @Test
    fun missingSettingsKeysFailSafeToOff() {
        val dir = tempDir()
        writeState(dir, """{"settings": {"httpsOnly": true, "v11Migrated": true}, "savedTabs": []}""")
        val s = BrowserStore(dir).load().settings
        assertFalse(s.backgroundPlaybackEnabled)
        assertFalse(s.keepLinksInBrowser)
        assertFalse(s.hideOpenInAppBanners)
        assertFalse(s.bottomToolbarEnabled)
        assertEquals(ToolbarConfig.DEFAULT, s.toolbarButtons)
    }

    @Test
    fun nullToolbarButtonsFailSafeToDefault() {
        val dir = tempDir()
        writeState(dir, """{"settings": {"v11Migrated": true, "toolbarButtons": null, "bottomToolbarEnabled": null}, "savedTabs": []}""")
        val s = BrowserStore(dir).load().settings
        assertFalse(s.bottomToolbarEnabled)
        assertEquals(ToolbarConfig.DEFAULT, s.toolbarButtons)
    }

    @Test
    fun optedInSettingsSurviveRoundTrip() {
        val dir = tempDir()
        val store = BrowserStore(dir)
        val base = store.load()
        store.save(
            base.copy(
                settings = base.settings.copy(
                    backgroundPlaybackEnabled = true,
                    keepLinksInBrowser = true,
                    hideOpenInAppBanners = true,
                    bottomToolbarEnabled = true,
                    toolbarButtons = listOf("back", "tabs", "share")
                )
            )
        )
        val s = BrowserStore(dir).load().settings
        assertTrue(s.backgroundPlaybackEnabled)
        assertTrue(s.keepLinksInBrowser)
        assertTrue(s.hideOpenInAppBanners)
        assertTrue(s.bottomToolbarEnabled)
        assertEquals(listOf("back", "tabs", "share"), s.toolbarButtons)
    }

    @Test
    fun toolbarSanitizeDropsUnknownAndKeepsOrder() {
        assertEquals(listOf("back", "tabs", "settings"), ToolbarConfig.sanitize(listOf("settings", "bogus", "tabs", "back", "tabs")))
        assertEquals(ToolbarConfig.DEFAULT, ToolbarConfig.sanitize(null))
        assertTrue(ToolbarConfig.sanitize(emptyList()).isEmpty())
    }

    @Test
    fun intentFallbackUrlIsPreferred() {
        val url = "intent://example.com/watch?v=1#Intent;scheme=https;package=com.example.app;S.browser_fallback_url=https%3A%2F%2Fexample.com%2Ffallback%3Fa%3D1%26b%3D2;end"
        assertEquals("https://example.com/fallback?a=1&b=2", LinkGuard.resolveInBrowserUrl(url))
    }

    @Test
    fun intentSchemeIsRebuiltWhenNoFallback() {
        assertEquals(
            "https://m.example.com/path?q=1",
            LinkGuard.resolveInBrowserUrl("intent://m.example.com/path?q=1#Intent;scheme=https;package=com.example.app;end")
        )
        assertEquals(
            "http://example.com/",
            LinkGuard.resolveInBrowserUrl("intent://example.com/#Intent;scheme=http;end")
        )
    }

    @Test
    fun intentWithNonWebSchemeAndNoFallbackIsRejected() {
        assertNull(LinkGuard.resolveInBrowserUrl("intent://scan/#Intent;scheme=zxing;package=com.example;end"))
        assertEquals("https://x", LinkGuard.resolveInBrowserUrl("intent://x#Intent;scheme=https;S.browser_fallback_url=javascript%3Aalert(1);end"))
        assertNull(LinkGuard.resolveInBrowserUrl("intent://x#Intent;scheme=zxing;S.browser_fallback_url=javascript%3Aalert(1);end"))
        assertNull(LinkGuard.resolveInBrowserUrl("https://example.com/"))
        assertFalse(LinkGuard.isWebUrl("http:javascript:alert(1)"))
        assertTrue(LinkGuard.allowsWebViewNavigation("https://example.com", false))
        assertTrue(LinkGuard.allowsWebViewNavigation("about:blank", false))
        assertFalse(LinkGuard.allowsWebViewNavigation("market://details?id=x", true))
        assertFalse(LinkGuard.allowsWebViewNavigation("tel:123", false))
        assertTrue(LinkGuard.allowsWebViewNavigation("tel:123", true))
    }

    @Test
    fun nonWebFallbackFallsBackToDeclaredWebScheme() {
        val url = "intent://example.com/p#Intent;scheme=https;S.browser_fallback_url=market%3A%2F%2Fdetails%3Fid%3Dx;end"
        assertEquals("https://example.com/p", LinkGuard.resolveInBrowserUrl(url))
    }

    @Test
    fun androidAppLinksResolveToWeb() {
        assertEquals("https://example.com/a/b", LinkGuard.resolveInBrowserUrl("android-app://com.example.app/https/example.com/a/b"))
        assertNull(LinkGuard.resolveInBrowserUrl("android-app://com.example.app/custom/example.com"))
    }

    @Test
    fun schemeClassification() {
        assertTrue(LinkGuard.isAppLinkScheme("intent://a#Intent;end"))
        assertTrue(LinkGuard.isAppLinkScheme(" Intent://a"))
        assertFalse(LinkGuard.isAppLinkScheme("https://example.com"))
        assertTrue(LinkGuard.isExternalAppScheme("tel:+123"))
        assertTrue(LinkGuard.isExternalAppScheme("mailto:a@b.c"))
        assertTrue(LinkGuard.isExternalAppScheme("sms:123"))
        assertFalse(LinkGuard.isExternalAppScheme("intent://x"))
        assertTrue(LinkGuard.isWebUrl("HTTPS://example.com"))
    }

    @Test
    fun backgroundPlaybackOnlyForRealWebTabs() {
        assertTrue(BackgroundPlayback.isPlayableTabUrl("https://example.com/watch"))
        assertFalse(BackgroundPlayback.isPlayableTabUrl("moon://newtab"))
        assertFalse(BackgroundPlayback.isPlayableTabUrl("about:blank"))
        assertFalse(BackgroundPlayback.isPlayableTabUrl(null))
        assertTrue(BackgroundPlayback.shouldRunService(true, true, "https://example.com"))
        assertFalse(BackgroundPlayback.shouldRunService(false, true, "https://example.com"))
        assertFalse(BackgroundPlayback.shouldRunService(true, false, "https://example.com"))
        assertFalse(BackgroundPlayback.shouldRunService(true, true, "moon://newtab"))
    }

    @Test
    fun smartForceDarkDetectsNativeDarkAndProtectsMedia() {
        val on = BrowserScripts.buildForceDarkJs(true)
        assertEquals(on, SmartForceDark.buildJs(true))
        assertTrue(on.contains("declaredDark"))
        assertTrue(on.contains("darkBackground"))
        assertTrue(on.contains("color-scheme"))
        assertTrue(on.contains("img, video, picture, canvas, svg, iframe"))
        assertTrue(on.contains("data-moon-bgimg"))
        val off = BrowserScripts.buildForceDarkJs(false)
        assertTrue(off.contains("moon-force-dark-css"))
        assertTrue(off.contains("remove()"))
        assertFalse(off.contains("invert("))
    }

    @Test
    fun bannerHiderKeepsScrollingAvailable() {
        val js = LinkGuard.HIDE_APP_BANNERS_JS
        assertTrue(js.contains("overflow: auto !important"))
        assertTrue(js.contains("reddit.com"))
        assertTrue(js.contains("youtube.com"))
        assertTrue(js.contains("display:none !important"))
    }
}
