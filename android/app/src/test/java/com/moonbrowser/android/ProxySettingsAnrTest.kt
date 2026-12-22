package com.moonbrowser.android

import com.moonbrowser.android.web.TabWebViewPool
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ProxySettingsAnrTest {
    @Test
    fun unrelatedToggleWithProxyOffDoesNotTouchProxyController() {
        // e.g. turning per-site controls ON while proxy stays off and no override is active
        assertFalse(TabWebViewPool.proxyUpdateNeeded("off", "", 0, "off", "", 0, overrideActive = false))
        assertFalse(TabWebViewPool.proxyUpdateNeeded("off", "127.0.0.1", 9050, "off", "127.0.0.1", 9050, overrideActive = false))
    }

    @Test
    fun proxyChangesStillApply() {
        assertTrue(TabWebViewPool.proxyUpdateNeeded("off", "", 0, "socks5", "127.0.0.1", 9050, overrideActive = false))
        assertTrue(TabWebViewPool.proxyUpdateNeeded("socks5", "127.0.0.1", 9050, "off", "", 0, overrideActive = true))
        assertTrue(TabWebViewPool.proxyUpdateNeeded("socks5", "127.0.0.1", 9050, "socks5", "127.0.0.1", 9150, overrideActive = true))
        assertTrue(TabWebViewPool.proxyUpdateNeeded("socks5", "127.0.0.1", 9050, "http", "127.0.0.1", 9050, overrideActive = true))
    }

    @Test
    fun unchangedActiveProxyIsNotReapplied() {
        assertFalse(TabWebViewPool.proxyUpdateNeeded("socks5", "127.0.0.1", 9050, "socks5", "127.0.0.1", 9050, overrideActive = true))
    }

    @Test
    fun activeOverrideWithProxyOffIsStillCleared() {
        assertTrue(TabWebViewPool.proxyUpdateNeeded("off", "", 0, "off", "", 0, overrideActive = true))
    }
}
