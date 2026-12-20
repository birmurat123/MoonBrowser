package com.moonbrowser.android.storage

import android.content.Context
import com.google.gson.Gson
import com.google.gson.GsonBuilder
import com.moonbrowser.android.model.PersistedBrowserState
import com.moonbrowser.android.model.SpeedDialItem
import com.moonbrowser.android.model.SupportedLanguages
import java.io.File

class BrowserStore(context: Context) {
    private val gson: Gson = GsonBuilder().setPrettyPrinting().create()
    private val stateFile = File(context.filesDir, "browser_state.json")

    fun load(): PersistedBrowserState {
        return try {
            if (stateFile.exists()) {
                val raw = stateFile.readText()
                val parsed = gson.fromJson(raw, PersistedBrowserState::class.java)
                    ?: PersistedBrowserState()
                val safeSpeedDial = parsed.speedDial.orEmpty().ifEmpty { SpeedDialItem.defaults() }
                val safeForceDark = parsed.forceDarkDomains.orEmpty()
                val safeWebRtc = parsed.webrtcAllowedDomains.orEmpty()
                val safeZoom = parsed.siteZoom.orEmpty()
                val safeSettings = parsed.settings.copy(
                    proxyMode = parsed.settings.proxyMode.orEmpty().ifBlank { "off" },
                    proxyHost = parsed.settings.proxyHost.orEmpty(),
                    skippedUpdateVersion = parsed.settings.skippedUpdateVersion.orEmpty(),
                    onboardingCompleted = if (raw.contains("\"onboardingCompleted\"")) {
                        parsed.settings.onboardingCompleted
                    } else {
                        true
                    }
                )
                val base = parsed.copy(
                    settings = safeSettings,
                    speedDial = safeSpeedDial,
                    forceDarkDomains = safeForceDark,
                    webrtcAllowedDomains = safeWebRtc,
                    siteZoom = safeZoom,
                    downloads = (parsed.downloads as List<com.moonbrowser.android.model.DownloadEntry>?).orEmpty()
                        .filter { it.filename != null && it.url != null && !it.ephemeral }
                        .take(com.moonbrowser.android.model.DownloadHistory.MAX)
                )
                // Upgrade older v1.0 state files so v1.1 full tracker protection is ON by default
                if (!raw.contains("\"v11Migrated\": true")) {
                    base.copy(
                        settings = base.settings.copy(
                            annoyancesEnabled = true,
                            easyPrivacyEnabled = true,
                            privacyListsEnabled = true,
                            cookieBannersEnabled = true,
                            fingerprintingProtection = true,
                            stripTrackingParams = true,
                            redirectAmp = true,
                            blockAutoplaySound = true,
                            themePreset = base.settings.themePreset.orEmpty().ifBlank { "moon_purple" },
                            accentHex = base.settings.accentHex.orEmpty().ifBlank { "#7C8CFF" },
                            translateTargetLang = SupportedLanguages.sanitize(base.settings.translateTargetLang),
                            v11Migrated = true
                        )
                    )
                } else {
                    base
                }
            } else {
                PersistedBrowserState()
            }
        } catch (_: Exception) {
            PersistedBrowserState()
        }
    }

    fun save(state: PersistedBrowserState) {
        try {
            val tmp = File(stateFile.parentFile, "browser_state.json.tmp")
            tmp.writeText(gson.toJson(state))
            java.nio.file.Files.move(
                tmp.toPath(),
                stateFile.toPath(),
                java.nio.file.StandardCopyOption.REPLACE_EXISTING
            )
        } catch (_: Exception) {
            // ignore disk errors
        }
    }
}
