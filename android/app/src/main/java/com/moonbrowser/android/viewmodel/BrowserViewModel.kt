package com.moonbrowser.android.viewmodel

import android.app.Activity
import android.app.Application
import android.app.DownloadManager
import android.app.role.RoleManager
import android.content.Context
import android.view.View
import android.webkit.WebChromeClient
import android.webkit.WebView
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.moonbrowser.android.adblock.AdBlockEngine
import com.moonbrowser.android.model.*
import com.moonbrowser.android.privacy.BlockCategory
import com.moonbrowser.android.privacy.PrivacyUtils
import com.moonbrowser.android.privacy.SafeGuardEngine
import com.moonbrowser.android.privacy.SafeGuardHit
import com.moonbrowser.android.storage.AppUpdateCheckResult
import com.moonbrowser.android.storage.BrowserProfile
import com.moonbrowser.android.storage.BrowserStore
import com.moonbrowser.android.storage.ProfileManager
import com.moonbrowser.android.storage.CrashRecoveryPrompt
import com.moonbrowser.android.storage.CrashRecoveryStore
import com.moonbrowser.android.storage.DataImporter
import com.moonbrowser.android.storage.DiscoveredLanPeer
import com.moonbrowser.android.storage.LanDiscoverySession
import com.moonbrowser.android.storage.LocalSyncPeerStore
import com.moonbrowser.android.storage.LocalWifiSync
import com.moonbrowser.android.storage.PairedSyncPeer
import com.moonbrowser.android.storage.ParsedPairingTarget
import com.moonbrowser.android.storage.SyncBookmarkDto
import com.moonbrowser.android.storage.SyncBundleDto
import com.moonbrowser.android.storage.SyncTabDto
import com.moonbrowser.android.storage.UpdateChecker
import com.moonbrowser.android.vault.VaultManager
import com.moonbrowser.android.media.BackgroundPlaybackService
import com.moonbrowser.android.web.BackgroundPlayback
import com.moonbrowser.android.web.TabSleepPolicy
import com.moonbrowser.android.web.TabWebViewPool
import com.moonbrowser.android.web.UserscriptManager
import com.moonbrowser.android.web.ConsoleLogEntry
import com.moonbrowser.android.web.DevToolsPageInfo
import com.moonbrowser.android.web.MediaItem
import com.moonbrowser.android.web.MediaSaver
import com.moonbrowser.android.web.MobileDevToolsStore
import com.moonbrowser.android.web.NetworkLogEntry
import com.moonbrowser.android.web.ReaderMode
import com.moonbrowser.android.web.UserscriptMeta
import com.moonbrowser.android.sync.LanSyncManager
import com.moonbrowser.android.sync.LanSyncPayload
import com.moonbrowser.android.sync.LanSyncSettings
import com.moonbrowser.android.web.WebTabCallbacks
import com.moonbrowser.android.web.PageTranslator
import com.moonbrowser.android.web.SiteChoice
import com.moonbrowser.android.web.SiteControlRules
import com.moonbrowser.android.web.SiteControls
import com.moonbrowser.android.ui.TabOrganizer
import com.moonbrowser.android.storage.BackupImportResult
import com.moonbrowser.android.storage.BackupPortability
import com.moonbrowser.android.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.net.URLEncoder
import java.security.SecureRandom
import javax.crypto.Cipher

data class BrowserUiState(
    /** Bumped when a new tab is opened by the user: the address bar takes focus + keyboard. */
    val addressFocusNonce: Int = 0,
    val tabs: List<TabState> = emptyList(),
    val activeTabId: String = "",
    val closedTabsCount: Int = 0,
    val closedTabs: List<ClosedTab> = emptyList(),
    val settings: BrowserSettings = BrowserSettings(),
    val bookmarks: List<Bookmark> = emptyList(),
    val history: List<HistoryEntry> = emptyList(),
    val downloads: List<DownloadEntry> = emptyList(),
    val speedDial: List<SpeedDialItem> = SpeedDialItem.defaults(),
    val forceDarkDomains: Set<String> = emptySet(),
    val webrtcAllowedDomains: Set<String> = emptySet(),
    val siteZoom: Map<String, Int> = emptyMap(),
    val jsDisabledDomains: Set<String> = emptySet(),
    val autoplayBlockedDomains: Set<String> = emptySet(),
    val autoplayAllowedDomains: Set<String> = emptySet(),
    val notificationsAllowedDomains: Set<String> = emptySet(),
    val notificationsBlockedDomains: Set<String> = emptySet(),
    val adblockMeta: AdBlockMeta = AdBlockMeta(),
    val activeSiteAdblockEnabled: Boolean = true,
    val activeSiteWebRtcAllowed: Boolean = false,
    val activeSiteForceDark: Boolean = false,
    val activeSiteZoom: Int = 100,
    val findActiveOrdinal: Int = 0,
    val findMatchCount: Int = 0,
    val httpsWarning: HttpsWarningPrompt? = null,
    val safeGuardWarning: SafeGuardWarningPrompt? = null,
    val tabHangWarning: TabHangPrompt? = null,
    val crashRecovery: CrashRecoveryPrompt? = null,
    val pendingSavePassword: PendingSavePassword? = null,
    val vaultInitialized: Boolean = false,
    val vaultUnlocked: Boolean = false,
    val vaultBiometricEnabled: Boolean = false,
    val vaultEntries: List<VaultEntry> = emptyList(),
    val breachCounts: Map<String, Long> = emptyMap(),
    val ghostProxyReady: Boolean = false,
    val ghostProxyStatus: String = "Configure Orbot (127.0.0.1:9050) or SOCKS5 proxy in Settings",
    val showOnboarding: Boolean = false,
    val isDefaultBrowser: Boolean = false,
    val appVersion: String = "1.1.21",
    val updateCheckResult: AppUpdateCheckResult? = null,
    val checkingForUpdates: Boolean = false,
    val updateProgress: Pair<Long, Long>? = null,
    val updateError: String? = null,
    val pendingSyncCode: String? = null,
    val syncingWifi: Boolean = false,
    val lastSyncSummary: String? = null,
    val pairedSyncPeers: List<PairedSyncPeer> = emptyList(),
    val discoveredLanPeers: Map<String, DiscoveredLanPeer> = emptyMap(),
    val lanDiscoveryEnabled: Boolean = false,
    val lanDiscoveryActive: Boolean = false,
    val userscripts: List<UserscriptMeta> = emptyList(),
    val lanSyncHosting: Boolean = false,
    val lanSyncHostAddress: String? = null,
    val lanSyncStatus: String? = null,
    val lanSyncBusy: Boolean = false,
    // Wave 3 opt-in UI state
    val profiles: List<BrowserProfile> = listOf(BrowserProfile()),
    val activeProfileId: String = ProfileManager.DEFAULT_ID,
    val detectedMedia: List<MediaItem> = emptyList(),
    val scanningMedia: Boolean = false,
    val devToolsConsole: List<ConsoleLogEntry> = emptyList(),
    val devToolsNetwork: List<NetworkLogEntry> = emptyList(),
    val devToolsPageInfo: DevToolsPageInfo = DevToolsPageInfo(),
    val statusMessage: String? = null
) {
    val activeTab: TabState? get() = tabs.find { it.id == activeTabId } ?: tabs.firstOrNull()
}

class BrowserViewModel(application: Application) : AndroidViewModel(application), WebTabCallbacks {

    companion object {
        val TAB_GROUPS = listOf(
            TabGroup("grp-purple", "Purple", 0xFF7C8CFF),
            TabGroup("grp-red", "Red", 0xFFFA1E4E),
            TabGroup("grp-teal", "Teal", 0xFF00E5C0),
            TabGroup("grp-amber", "Amber", 0xFFF5B942)
        )
    }

    private val profileManager = ProfileManager(application.filesDir)
    private var store = BrowserStore(application, profileManager.activeProfileId())
    private val devToolsStore = MobileDevToolsStore()
    private val crashStore = CrashRecoveryStore(application)
    private val initialPersisted = store.load()
    private val initialCrashRecovery = crashStore.detectUncleanExitAndMarkActive()
    private val farbleSeed = SecureRandom().nextInt()
    private val closedStack = ArrayDeque<ClosedTab>()

    val adBlock = AdBlockEngine(
        listsDir = File(application.filesDir, "adblock_lists"),
        initialEnabled = initialPersisted.settings.adblockEnabled,
        initialAnnoyances = initialPersisted.settings.annoyancesEnabled,
        initialEasyPrivacy = initialPersisted.settings.easyPrivacyEnabled,
        initialPrivacyLists = initialPersisted.settings.privacyListsEnabled,
        initialCookieBanners = initialPersisted.settings.cookieBannersEnabled,
        initialDisabledDomains = initialPersisted.adblockDisabledDomains
    )

    val safeGuard = SafeGuardEngine(File(application.filesDir, "adblock_lists"))

    val vault = VaultManager(
        vaultFile = File(application.filesDir, "vault.moonvault"),
        bioKeyFile = File(application.filesDir, "vault_bio.json")
    )

    val userscripts = UserscriptManager(File(application.filesDir, "userscripts"))
    private val lanSyncManager = LanSyncManager()
    val webPool = TabWebViewPool(application, adBlock, safeGuard, this, userscripts)
    private val httpAllowedHosts = HashSet<String>()
    private val safeGuardAllowedHosts = HashSet<String>()
    private var lanDiscoverySession: LanDiscoverySession? = null

    private val _uiState = MutableStateFlow(buildInitialUiState())
    val uiState: StateFlow<BrowserUiState> = _uiState.asStateFlow()

    init {
        val initSettings = initialPersisted.settings
        if (initSettings.proxyMode != "off" && initSettings.proxyHost.isNotBlank() && initSettings.proxyPort > 0) {
            webPool.applyProxyOverride(initSettings.proxyMode, initSettings.proxyHost, initSettings.proxyPort)
            checkGhostProxyNow()
        } else {
            // One automatic check per launch, a few seconds after the UI is up; never in Ghost mode.
            viewModelScope.launch {
                delay(4_000L)
                val st = _uiState.value
                val ghostActive = st.tabs.firstOrNull { it.id == st.activeTabId }?.isGhost == true
                if (!UpdateChecker.shouldAutoCheck(ghostActive, st.settings.proxyMode != "off")) return@launch
                val res = UpdateChecker.checkForUpdate(
                    currentVersion = st.appVersion,
                    skipped = st.settings.skippedUpdateVersion,
                    manual = false,
                    isProxyMode = false
                )
                if (res.status == "update_available") {
                    _uiState.update { it.copy(updateCheckResult = res) }
                }
            }
        }
        viewModelScope.launch {
            // Restored download history: one status pass (marks moved/deleted files), no polling.
            refreshDownloadStatuses()
            // Lazy-load full 14 filter lists & SafeGuard disk lists off the main UI thread!
            withContext(Dispatchers.IO) {
                adBlock.reloadFromDisk()
                safeGuard.reloadFromDisk()
            }
            _uiState.update { it.copy(adblockMeta = adBlock.meta) }

            val openphishFile = File(File(application.filesDir, "adblock_lists"), SafeGuardEngine.OPENPHISH_FILENAME)
            if (!openphishFile.exists() && initSettings.proxyMode == "off") {
                safeGuard.updateOpenPhishOnline()
            }
            if (adBlock.needsDailyUpdate()) {
                val meta = adBlock.updateListsOnline()
                if (_uiState.value.settings.proxyMode == "off") {
                    safeGuard.updateOpenPhishOnline()
                } else {
                    safeGuard.reloadFromDisk()
                }
                _uiState.update { it.copy(adblockMeta = meta) }
            }
        }

        viewModelScope.launch {
            while (isActive) {
                delay(30_000L)
                // 30-second dirty-checked atomic session autosave (zero telemetry, skips incognito/Ghost)
                autosaveSessionIfDirty()

                val timeoutMin = _uiState.value.settings.sleepTimeoutMinutes
                if (timeoutMin <= 0) continue
                val cutoff = System.currentTimeMillis() - (timeoutMin * 60_000L)
                val activeId = _uiState.value.activeTabId
                val toSleep = _uiState.value.tabs.filter {
                    TabSleepPolicy.shouldAutoSleep(it, activeId, cutoff)
                }
                if (toSleep.isNotEmpty()) {
                    toSleep.forEach { webPool.sleepTab(it.id) }
                    val ids = toSleep.map { it.id }.toSet()
                    _uiState.update { st ->
                        st.copy(tabs = st.tabs.map { if (it.id in ids) it.copy(sleeping = true, loading = false) else it })
                    }
                }
            }
        }
    }

    private fun buildInitialUiState(): BrowserUiState {
        val settings = initialPersisted.settings
        // Defensive: persisted lists/strings may be null if a state file was written oddly.
        val savedTabs = (initialPersisted.savedTabs as List<SavedTab>?).orEmpty().filter { (it.url as String?) != null }
        val tabs: List<TabState>
        val activeId: String

        if (settings.restoreTabsOnStartup && savedTabs.isNotEmpty()) {
            val activeIdx = initialPersisted.activeTabIndex.coerceIn(0, savedTabs.lastIndex)
            tabs = savedTabs.mapIndexed { idx, st ->
                TabState(
                    url = st.url,
                    title = ((st.title as String?) ?: "").ifBlank { st.url },
                    incognito = false,
                    sleeping = idx != activeIdx && st.url != "moon://newtab",
                    pinned = st.pinned,
                    groupId = st.groupId,
                    groupName = (st.groupName as String?) ?: ""
                )
            }
            activeId = tabs[activeIdx].id
        } else {
            val t = TabState(url = settings.homepage, title = "New Tab", incognito = false, sleeping = false)
            tabs = listOf(t)
            activeId = t.id
        }

        val actUrl = tabs.find { it.id == activeId }?.url ?: ""
        val actHost = AdBlockEngine.extractHost(actUrl)

        return BrowserUiState(
            tabs = tabs,
            activeTabId = activeId,
            settings = settings,
            bookmarks = (initialPersisted.bookmarks as List<Bookmark>?).orEmpty(),
            history = (initialPersisted.history as List<HistoryEntry>?).orEmpty(),
            speedDial = initialPersisted.speedDial.ifEmpty { SpeedDialItem.defaults() },
            forceDarkDomains = initialPersisted.forceDarkDomains,
            webrtcAllowedDomains = initialPersisted.webrtcAllowedDomains,
            siteZoom = initialPersisted.siteZoom,
            jsDisabledDomains = initialPersisted.jsDisabledDomains,
            autoplayBlockedDomains = initialPersisted.autoplayBlockedDomains,
            autoplayAllowedDomains = initialPersisted.autoplayAllowedDomains,
            notificationsAllowedDomains = initialPersisted.notificationsAllowedDomains,
            notificationsBlockedDomains = initialPersisted.notificationsBlockedDomains,
            profiles = profileManager.list(),
            activeProfileId = profileManager.activeProfileId(),
            downloads = initialPersisted.downloads,
            adblockMeta = adBlock.meta,
            activeSiteAdblockEnabled = adBlock.isActiveForUrl(actUrl),
            activeSiteWebRtcAllowed = actHost.isNotEmpty() && actHost in initialPersisted.webrtcAllowedDomains,
            activeSiteForceDark = actHost.isNotEmpty() && actHost in initialPersisted.forceDarkDomains,
            activeSiteZoom = initialPersisted.siteZoom[actHost] ?: 100,
            vaultInitialized = vault.isInitialized,
            vaultUnlocked = vault.isUnlocked,
            vaultBiometricEnabled = vault.isBiometricEnabled,
            showOnboarding = !initialPersisted.settings.onboardingCompleted,
            isDefaultBrowser = queryIsDefaultBrowser(),
            appVersion = currentAppVersionName(),
            crashRecovery = initialCrashRecovery
        )
    }

    fun autosaveSessionIfDirty(force: Boolean = false) {
        val st = _uiState.value
        val normalTabs = st.tabs.filterNot { it.incognito || it.isGhost }
        val activeIdx = normalTabs.indexOfFirst { it.id == st.activeTabId }.coerceAtLeast(0)
        crashStore.autosaveIfDirty(
            tabs = normalTabs.map { SavedTab(it.url, it.title, it.pinned, it.groupId, (it.groupName as String?) ?: "") },
            activeTabIndex = activeIdx,
            force = force
        )
    }

    fun markCleanExit() {
        autosaveSessionIfDirty(force = true)
        crashStore.markCleanExit()
    }

    fun restoreCrashedSession() {
        val prompt = _uiState.value.crashRecovery ?: return
        val saved = (prompt.session.tabs as List<SavedTab>?).orEmpty().filter { (it.url as String?) != null }
        if (saved.isEmpty()) {
            dismissCrashRecovery()
            return
        }
        val actIdx = prompt.session.activeTabIndex.coerceIn(0, saved.lastIndex)
        val restored = saved.mapIndexed { idx, st ->
            TabState(
                url = st.url,
                title = ((st.title as String?) ?: "").ifBlank { st.url },
                incognito = false,
                sleeping = idx != actIdx,
                pinned = st.pinned,
                groupId = st.groupId,
                groupName = (st.groupName as String?) ?: ""
            )
        }
        val newActiveId = restored[actIdx].id
        _uiState.update {
            it.copy(
                tabs = restored,
                activeTabId = newActiveId,
                crashRecovery = null,
                statusMessage = "Restored ${restored.size} tab(s) from local autosave"
            )
        }
        persist()
        autosaveSessionIfDirty(force = true)
    }

    fun dismissCrashRecovery() {
        _uiState.update { it.copy(crashRecovery = null) }
        autosaveSessionIfDirty(force = true)
    }

    fun reloadHungTab() {
        val warn = _uiState.value.tabHangWarning ?: return
        val tab = _uiState.value.tabs.find { it.id == warn.tabId }
        _uiState.update { it.copy(tabHangWarning = null) }
        if (tab != null) {
            webPool.recreateTab(tab.id, tab.url, tab.incognito || tab.isGhost, tab.isGhost)
            _uiState.update { it.copy(statusMessage = "Reloading tab cleanly...") }
        }
    }

    fun killHungTab() {
        val warn = _uiState.value.tabHangWarning ?: return
        _uiState.update { it.copy(tabHangWarning = null) }
        webPool.terminateHungRenderer(warn.tabId)
        closeTab(warn.tabId)
        _uiState.update { it.copy(statusMessage = "Unresponsive tab killed") }
    }

    fun dismissTabHangWarning() {
        _uiState.update { it.copy(tabHangWarning = null) }
    }

    private fun currentAppVersionName(): String {
        return try {
            val app = getApplication<Application>()
            app.packageManager.getPackageInfo(app.packageName, 0).versionName ?: "1.1.6"
        } catch (_: Throwable) {
            "1.1.6"
        }
    }

    fun checkForUpdatesNow() {
        val st = _uiState.value
        if (st.checkingForUpdates) return
        _uiState.update { it.copy(checkingForUpdates = true) }
        viewModelScope.launch {
            val res = UpdateChecker.checkForUpdate(
                currentVersion = st.appVersion,
                skipped = st.settings.skippedUpdateVersion,
                manual = true,
                isProxyMode = st.settings.proxyMode != "off"
            )
            _uiState.update {
                it.copy(
                    checkingForUpdates = false,
                    updateCheckResult = res,
                    statusMessage = res.message
                )
            }
        }
    }

    /** "Ask again next time" (also Esc/back/X): hide for this session only. */
    fun dismissUpdateBanner() {
        updateJob?.cancel()
        _uiState.update { st ->
            if (st.updateCheckResult?.status == "update_available") {
                st.copy(updateCheckResult = null, updateProgress = null, updateError = null)
            } else st
        }
    }

    /** "Skip this version": remembered locally; newer versions still prompt. */
    fun skipUpdateVersion() {
        val ver = _uiState.value.updateCheckResult?.latestVersion ?: return
        updateSettings(_uiState.value.settings.copy(skippedUpdateVersion = ver))
        dismissUpdateBanner()
    }

    private var updateJob: kotlinx.coroutines.Job? = null
    @Volatile private var updateCancelled = false
    private var pendingInstallApk: File? = null

    fun startUpdateDownload() {
        val res = _uiState.value.updateCheckResult ?: return
        if (updateJob?.isActive == true) return
        updateCancelled = false
        _uiState.update { it.copy(updateProgress = 0L to -1L, updateError = null) }
        updateJob = viewModelScope.launch {
            try {
                val app = getApplication<Application>()
                val apk = UpdateChecker.downloadVerified(
                    res, File(app.cacheDir, "updates"),
                    onProgress = { done, total -> _uiState.update { it.copy(updateProgress = done to total) } },
                    isCancelled = { updateCancelled }
                )
                _uiState.update { it.copy(updateProgress = null) }
                launchApkInstall(apk)
            } catch (e: Exception) {
                val msg = if (updateCancelled) "Download cancelled." else (e.message ?: "Update failed.")
                _uiState.update { it.copy(updateProgress = null, updateError = msg) }
            }
        }
    }

    fun cancelUpdateDownload() {
        updateCancelled = true
    }

    /** Called from onResume: continue after the user allowed "install unknown apps". */
    fun resumePendingInstall() {
        val apk = pendingInstallApk ?: return
        val app = getApplication<Application>()
        if (app.packageManager.canRequestPackageInstalls()) launchApkInstall(apk)
    }

    private fun launchApkInstall(apk: File) {
        val app = getApplication<Application>()
        if (!app.packageManager.canRequestPackageInstalls()) {
            pendingInstallApk = apk
            val i = android.content.Intent(
                android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                android.net.Uri.parse("package:" + app.packageName)
            ).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
            runCatching { app.startActivity(i) }
            _uiState.update { it.copy(updateError = "Allow MoonBrowser to install apps, then come back to finish the update.") }
            return
        }
        pendingInstallApk = null
        val uri = androidx.core.content.FileProvider.getUriForFile(app, app.packageName + ".fileprovider", apk)
        val i = android.content.Intent(android.content.Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION or android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { app.startActivity(i) }.onFailure {
            _uiState.update { it.copy(updateError = "Couldn't open the installer.") }
        }
    }

    private fun queryIsDefaultBrowser(): Boolean {
        return try {
            val rm = getApplication<Application>().getSystemService(RoleManager::class.java)
            rm?.isRoleHeld(RoleManager.ROLE_BROWSER) == true
        } catch (_: Throwable) {
            false
        }
    }

    fun refreshDefaultBrowserStatus() {
        _uiState.update { it.copy(isDefaultBrowser = queryIsDefaultBrowser()) }
    }

    fun dismissDefaultBrowserPrompt() {
        _uiState.update {
            it.copy(settings = it.settings.copy(defaultBrowserPromptDismissed = true))
        }
        persist()
    }

    fun previewTheme(themePreset: String, accentHex: String) {
        _uiState.update {
            it.copy(settings = it.settings.copy(themePreset = themePreset, accentHex = accentHex))
        }
    }

    fun completeOnboarding(themePreset: String? = null, accentHex: String? = null) {
        _uiState.update { st ->
            st.copy(
                showOnboarding = false,
                settings = st.settings.copy(
                    onboardingCompleted = true,
                    themePreset = themePreset ?: st.settings.themePreset,
                    accentHex = accentHex ?: st.settings.accentHex
                )
            )
        }
        persist()
    }

    fun saveUserscript(source: String) {
        try {
            userscripts.saveScript(source)
            _uiState.update { it.copy(userscripts = userscripts.list(), statusMessage = "Userscript saved") }
        } catch (e: Exception) {
            _uiState.update { it.copy(statusMessage = e.message ?: "Failed to save userscript") }
        }
    }

    fun toggleUserscript(id: String, enabled: Boolean) {
        val list = userscripts.toggleScript(id, enabled)
        _uiState.update { it.copy(userscripts = list) }
    }

    fun getUserscriptSource(id: String): String? = userscripts.getScriptSource(id)

    fun editUserscript(id: String, source: String) {
        try {
            userscripts.updateScript(id, source)
            _uiState.update { it.copy(userscripts = userscripts.list(), statusMessage = appString(R.string.userscript_updated)) }
        } catch (e: Exception) {
            _uiState.update { it.copy(statusMessage = e.message ?: appString(R.string.userscript_save_failed)) }
        }
    }

    fun deleteUserscript(id: String) {
        val list = userscripts.deleteScript(id)
        _uiState.update { it.copy(userscripts = list, statusMessage = "Userscript deleted") }
    }

    fun installUserscriptFromUrl(url: String) {
        if (!_uiState.value.settings.userscriptsEnabled) return
        if (!UserscriptManager.isValidInstallUrl(url)) {
            _uiState.update { it.copy(statusMessage = appString(R.string.userscript_url_invalid)) }
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val src = UserscriptManager.fetchScriptFromUrl(url)
                val hint = url.substringAfterLast('/').substringBefore('?').ifBlank { null }
                userscripts.saveScript(src, hint)
                withContext(Dispatchers.Main) {
                    _uiState.update {
                        it.copy(
                            userscripts = userscripts.list(),
                            statusMessage = appString(R.string.userscript_url_installed)
                        )
                    }
                }
            } catch (e: Exception) {
                withContext(Dispatchers.Main) {
                    _uiState.update {
                        it.copy(statusMessage = e.message ?: appString(R.string.userscript_save_failed))
                    }
                }
            }
        }
    }

    fun installUserscriptPreset(presetId: String) {
        if (!_uiState.value.settings.userscriptsEnabled) return
        try {
            val meta = userscripts.installPreset(presetId)
            _uiState.update {
                it.copy(
                    userscripts = userscripts.list(),
                    statusMessage = appString(R.string.userscript_preset_installed, meta.name)
                )
            }
        } catch (e: Exception) {
            _uiState.update { it.copy(statusMessage = e.message ?: appString(R.string.userscript_save_failed)) }
        }
    }

    fun removeUserscriptPreset(presetId: String) {
        val list = userscripts.removePreset(presetId)
        _uiState.update { it.copy(userscripts = list, statusMessage = appString(R.string.userscript_preset_removed)) }
    }

    // --- Wave 4: Account-free LAN Sync (OFF by default) ---
    private fun buildLanSyncPayload(): LanSyncPayload {
        val st = _uiState.value
        val normalTabs = st.tabs.filterNot { it.incognito || it.isGhost }.map {
            SavedTab(it.url, it.title, it.pinned, it.groupId, (it.groupName as String?) ?: "")
        }
        return LanSyncPayload(
            bookmarks = st.bookmarks,
            tabs = normalTabs,
            settings = LanSyncSettings.fromBrowserSettings(st.settings),
            updatedAt = System.currentTimeMillis()
        )
    }

    private fun applyMergedLanSyncPayload(merged: LanSyncPayload) {
        _uiState.update { st ->
            val existingUrls = st.tabs.map { it.url.trim() }.toHashSet()
            val addedTabs = merged.tabs.filter { it.url.isNotBlank() && it.url.trim() !in existingUrls }.map {
                TabState(
                    url = it.url,
                    title = it.title.ifBlank { it.url },
                    pinned = it.pinned,
                    groupId = it.groupId,
                    groupName = (it.groupName as String?) ?: ""
                )
            }
            val nextSettings = merged.settings.applyTo(st.settings)
            st.copy(
                bookmarks = merged.bookmarks,
                tabs = st.tabs + addedTabs,
                settings = nextSettings
            )
        }
        persist()
    }

    fun stopLanSyncHost() {
        lanSyncManager.stopHost()
        _uiState.update {
            it.copy(
                lanSyncHosting = false,
                lanSyncHostAddress = null
            )
        }
    }

    fun toggleLanSyncHost(enable: Boolean, pin: String) {
        if (!enable) {
            stopLanSyncHost()
            _uiState.update { it.copy(lanSyncStatus = appString(R.string.lan_sync_host_stopped)) }
            return
        }
        if (!_uiState.value.settings.lanSyncEnabled) return
        val cleanPin = pin.trim()
        if (!LanSyncManager.isStrongPairingKey(cleanPin)) {
            _uiState.update { it.copy(lanSyncStatus = appString(R.string.lan_sync_pin_short)) }
            return
        }
        try {
            val port = lanSyncManager.startHost(
                port = LanSyncManager.DEFAULT_PORT,
                pinProvider = { cleanPin },
                localPayloadProvider = { buildLanSyncPayload() },
                onMergedRemote = { merged ->
                    viewModelScope.launch(Dispatchers.Main) {
                        applyMergedLanSyncPayload(merged)
                        _uiState.update {
                            it.copy(lanSyncStatus = appString(R.string.lan_sync_merged_ok, merged.bookmarks.size, merged.tabs.size))
                        }
                    }
                }
            )
            val ip = LanSyncManager.localWifiIpAddress() ?: "127.0.0.1"
            val addr = "$ip:$port"
            _uiState.update {
                it.copy(
                    lanSyncHosting = true,
                    lanSyncHostAddress = addr,
                    lanSyncStatus = appString(R.string.lan_sync_hosting_at, addr)
                )
            }
        } catch (e: Exception) {
            stopLanSyncHost()
            _uiState.update { it.copy(lanSyncStatus = e.message ?: appString(R.string.lan_sync_failed)) }
        }
    }

    fun lanSyncPull(peer: String, pin: String) {
        if (!_uiState.value.settings.lanSyncEnabled) return
        _uiState.update { it.copy(lanSyncBusy = true, lanSyncStatus = appString(R.string.lan_sync_syncing)) }
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val remote = LanSyncManager.pullFromPeer(peer, pin)
                val merged = LanSyncManager.mergePayloads(buildLanSyncPayload(), remote)
                withContext(Dispatchers.Main) {
                    applyMergedLanSyncPayload(merged)
                    val msg = appString(R.string.lan_sync_merged_ok, merged.bookmarks.size, merged.tabs.size)
                    _uiState.update { it.copy(lanSyncBusy = false, lanSyncStatus = msg, statusMessage = msg) }
                }
            } catch (e: Exception) {
                withContext(Dispatchers.Main) {
                    val msg = e.message ?: appString(R.string.lan_sync_failed)
                    _uiState.update { it.copy(lanSyncBusy = false, lanSyncStatus = msg, statusMessage = msg) }
                }
            }
        }
    }

    fun lanSyncPush(peer: String, pin: String) {
        if (!_uiState.value.settings.lanSyncEnabled) return
        _uiState.update { it.copy(lanSyncBusy = true, lanSyncStatus = appString(R.string.lan_sync_syncing)) }
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val merged = LanSyncManager.pushToPeer(peer, pin, buildLanSyncPayload())
                withContext(Dispatchers.Main) {
                    applyMergedLanSyncPayload(merged)
                    val msg = appString(R.string.lan_sync_pushed_ok, merged.bookmarks.size, merged.tabs.size)
                    _uiState.update { it.copy(lanSyncBusy = false, lanSyncStatus = msg, statusMessage = msg) }
                }
            } catch (e: Exception) {
                withContext(Dispatchers.Main) {
                    val msg = e.message ?: appString(R.string.lan_sync_failed)
                    _uiState.update { it.copy(lanSyncBusy = false, lanSyncStatus = msg, statusMessage = msg) }
                }
            }
        }
    }

    fun reopenOnboarding() {
        _uiState.update { it.copy(showOnboarding = true) }
    }

    fun importBookmarksText(rawText: String) {
        val parsed = DataImporter.parseBookmarks(rawText)
        if (parsed.isEmpty()) {
            _uiState.update { it.copy(statusMessage = "No bookmarks found in selected file") }
            return
        }
        var added = 0
        var skipped = 0
        _uiState.update { st ->
            val existing = st.bookmarks.map { it.url.trim().trimEnd('/').lowercase() }.toMutableSet()
            val next = ArrayList(st.bookmarks)
            for ((title, url) in parsed) {
                if (url.any { it.isISOControl() } || url.length > 4096) {
                    skipped++
                    continue
                }
                val safeTitle = title.filterNot { it.isISOControl() }.trim().take(500).ifBlank { url }
                val key = url.trim().trimEnd('/').lowercase()
                if (existing.add(key)) {
                    next.add(Bookmark(title = safeTitle, url = url.trim()))
                    added++
                } else {
                    skipped++
                }
            }
            st.copy(
                bookmarks = next,
                statusMessage = "Imported $added bookmark(s) ($skipped duplicate(s) skipped)"
            )
        }
        if (added > 0) persist()
    }

    fun importPasswordsCsvText(rawText: String) {
        if (!vault.isUnlocked) {
            _uiState.update { it.copy(statusMessage = "Create or unlock your local Password Vault first") }
            return
        }
        val rows = DataImporter.parsePasswordsCsv(rawText)
        if (rows.isEmpty()) {
            _uiState.update { it.copy(statusMessage = "No valid password rows found in CSV") }
            return
        }
        val existing = try { vault.listEntries() } catch (_: Exception) { emptyList() }
        var added = 0
        var skipped = 0
        for (r in rows) {
            val dup = existing.any {
                it.origin.equals(r.origin, ignoreCase = true) &&
                    it.username == r.username &&
                    it.password == r.password &&
                    (r.totpSecret.isEmpty() || it.totpSecret == r.totpSecret)
            }
            if (dup) {
                skipped++
                continue
            }
            try {
                vault.upsertEntry(null, r.origin, r.username, r.password, r.notes, r.totpSecret)
                added++
            } catch (_: Exception) {
            }
        }
        refreshVaultState("Imported $added password(s) into vault ($skipped duplicate(s) skipped)")
    }

    fun getActiveWebView(uiContext: Context? = null): WebView? {
        val tab = _uiState.value.activeTab ?: return null
        if (tab.url == "moon://newtab") return null
        if (tab.sleeping) {
            viewModelScope.launch {
                _uiState.update { st ->
                    st.copy(tabs = st.tabs.map { if (it.id == tab.id) it.copy(sleeping = false, lastActiveMs = System.currentTimeMillis()) else it })
                }
            }
        }
        val wv = webPool.getOrCreate(tab.id, tab.url, tab.incognito || tab.isGhost, uiContext, tab.isGhost)
        webPool.pauseBackgroundTabs(tab.id)
        return wv
    }

    fun checkGhostProxyNow(tryDefaultOrbot: Boolean = false) {
        viewModelScope.launch {
            val s = _uiState.value.settings
            val (mode, host, port) = if (s.proxyMode != "off" && s.proxyHost.isNotBlank() && s.proxyPort > 0) {
                Triple(s.proxyMode, s.proxyHost.trim(), s.proxyPort)
            } else if (tryDefaultOrbot) {
                Triple("socks5", "127.0.0.1", 9050)
            } else {
                Triple("off", "", 0)
            }
            if (mode == "off" || host.isBlank() || port <= 0) {
                _uiState.update {
                    it.copy(
                        ghostProxyReady = false,
                        ghostProxyStatus = "No Tor/SOCKS5 proxy active — Ghost tabs fail closed. Start Orbot (127.0.0.1:9050) or set a proxy in Settings."
                    )
                }
                return@launch
            }
            val reachable = withContext(Dispatchers.IO) {
                try {
                    java.net.Socket().use { sock ->
                        sock.connect(java.net.InetSocketAddress(host, port), 1500)
                        true
                    }
                } catch (_: Exception) {
                    false
                }
            }
            if (reachable) {
                val ok = webPool.applyProxyOverride(mode, host, port)
                _uiState.update {
                    it.copy(
                        ghostProxyReady = ok,
                        ghostProxyStatus = if (ok) "Ghost Proxy Ready ($mode://$host:$port)" else "WebView proxy override unsupported on this device (fail-closed)"
                    )
                }
                val active = _uiState.value.activeTab
                if (ok && active != null && active.isGhost && active.url != "moon://newtab") {
                    webPool.navigate(active.id, active.url)
                }
            } else {
                _uiState.update {
                    it.copy(
                        ghostProxyReady = false,
                        ghostProxyStatus = "Cannot reach $mode://$host:$port — Ghost tabs fail closed until Orbot/proxy is running."
                    )
                }
            }
        }
    }

    fun detachActivityContext() = webPool.detachActivityContext()

    fun resolveInputToUrl(raw: String): String {
        val trimmed = raw.trim()
        val settings = _uiState.value.settings
        if (trimmed.isEmpty()) return settings.homepage
        if (trimmed.equals("moon://newtab", true) || trimmed.equals("about:newtab", true)) return "moon://newtab"
        if (trimmed.startsWith("https://") || trimmed.startsWith("http://")) return trimmed
        val looksLikeHost = !trimmed.contains(' ') && (
            trimmed.startsWith("localhost") ||
                trimmed.startsWith("127.0.0.1") ||
                (trimmed.contains('.') && !trimmed.startsWith('.') && !trimmed.endsWith('.'))
            )
        if (looksLikeHost) {
            return if (trimmed.startsWith("localhost") || trimmed.startsWith("127.0.0.1")) {
                "http://$trimmed"
            } else {
                "https://$trimmed"
            }
        }
        val q = URLEncoder.encode(trimmed, "UTF-8")
        return when (settings.searchEngine) {
            "duckduckgo" -> "https://duckduckgo.com/?q=$q"
            "bing" -> "https://www.bing.com/search?q=$q"
            "startpage" -> "https://www.startpage.com/do/search?q=$q"
            "custom" -> if (settings.customSearchUrl.contains("%s")) {
                settings.customSearchUrl.replace("%s", q)
            } else "https://www.google.com/search?q=$q"
            else -> "https://www.google.com/search?q=$q"
        }
    }

    fun navigate(input: String) {
        val tab = _uiState.value.activeTab ?: return
        val resolved = resolveInputToUrl(input)
        val url = if (resolved.startsWith("http://") || resolved.startsWith("https://")) {
            PrivacyUtils.sanitizeNavigationUrl(
                resolved,
                _uiState.value.settings.stripTrackingParams,
                _uiState.value.settings.redirectAmp
            )
        } else {
            resolved
        }
        val host = AdBlockEngine.extractHost(url)
        _uiState.update { st ->
            st.copy(
                httpsWarning = null,
                tabs = st.tabs.map { if (it.id == tab.id) it.copy(url = url, sleeping = false) else it },
                activeSiteAdblockEnabled = adBlock.isActiveForUrl(url),
                activeSiteWebRtcAllowed = host.isNotEmpty() && host in st.webrtcAllowedDomains,
                activeSiteForceDark = host.isNotEmpty() && host in st.forceDarkDomains,
                activeSiteZoom = st.siteZoom[host] ?: 100
            )
        }
        if (url == "moon://newtab") {
            val others = _uiState.value.tabs.filter { it.id != tab.id }
            webPool.destroyTab(
                tabId = tab.id,
                wasIncognito = tab.incognito,
                anyIncognitoRemaining = others.any { it.incognito && !it.isGhost },
                wasGhost = tab.isGhost,
                anyGhostRemaining = others.any { it.isGhost },
                hasNormalTabs = others.any { !it.incognito && !it.isGhost }
            )
            return
        }
        val existed = webPool.hasView(tab.id)
        if (tab.isGhost && !_uiState.value.ghostProxyReady) {
            checkGhostProxyNow(tryDefaultOrbot = true)
            return
        }
        webPool.getOrCreate(tab.id, url, tab.incognito || tab.isGhost, isGhost = tab.isGhost)
        if (existed) webPool.navigate(tab.id, url)
    }

    fun createTab(url: String? = null, incognito: Boolean = false, isGhost: Boolean = false) {
        val target = if (!url.isNullOrBlank()) resolveInputToUrl(url) else _uiState.value.settings.homepage
        val tab = TabState(
            url = target,
            title = if (isGhost) "Ghost Tab" else if (incognito) "Private Tab" else "New Tab",
            incognito = incognito || isGhost,
            isGhost = isGhost,
            sleeping = false
        )
        if (isGhost) {
            checkGhostProxyNow(tryDefaultOrbot = true)
        }
        val host = AdBlockEngine.extractHost(target)
        _uiState.update {
            it.copy(
                tabs = it.tabs + tab,
                activeTabId = tab.id,
                addressFocusNonce = if (url.isNullOrBlank()) it.addressFocusNonce + 1 else it.addressFocusNonce,
                httpsWarning = null,
                safeGuardWarning = null,
                activeSiteAdblockEnabled = adBlock.isActiveForUrl(target),
                activeSiteWebRtcAllowed = host.isNotEmpty() && host in it.webrtcAllowedDomains,
                activeSiteForceDark = host.isNotEmpty() && host in it.forceDarkDomains,
                activeSiteZoom = it.siteZoom[host] ?: 100
            )
        }
        persist()
    }

    fun switchTab(tabId: String) {
        if (fullscreenTabId != null && fullscreenTabId != tabId) {
            exitFullscreenCustomView()
        }
        val target = _uiState.value.tabs.find { it.id == tabId } ?: return
        val host = AdBlockEngine.extractHost(target.url)
        _uiState.update { st ->
            st.copy(
                activeTabId = tabId,
                httpsWarning = null,
                safeGuardWarning = null,
                activeSiteAdblockEnabled = adBlock.isActiveForUrl(target.url),
                activeSiteWebRtcAllowed = host.isNotEmpty() && host in st.webrtcAllowedDomains,
                activeSiteForceDark = host.isNotEmpty() && host in st.forceDarkDomains,
                activeSiteZoom = st.siteZoom[host] ?: 100,
                tabs = st.tabs.map {
                    if (it.id == tabId) it.copy(sleeping = false, lastActiveMs = System.currentTimeMillis()) else it
                }
            )
        }
        persistSoon()
        webPool.pauseBackgroundTabs(tabId)
    }

    fun closeTab(tabId: String) {
        if (fullscreenTabId == tabId) {
            exitFullscreenCustomView()
        }
        val cur = _uiState.value
        val closing = cur.tabs.find { it.id == tabId } ?: return
        if (!TabOrganizer.canClose(closing, cur.settings.tabGroupsEnabled)) {
            _uiState.update { it.copy(statusMessage = appString(R.string.tab_pinned_close_blocked)) }
            return
        }
        if (!closing.incognito && closing.url.isNotBlank() && closing.url != "moon://newtab") {
            closedStack.addLast(ClosedTab(closing.url, closing.title, closing.pinned, closing.groupId, (closing.groupName as String?) ?: ""))
            while (closedStack.size > 20) closedStack.removeFirst()
        }
        val remaining = cur.tabs.filterNot { it.id == tabId }
        val anyIncogLeft = remaining.any { it.incognito && !it.isGhost }
        val anyGhostLeft = remaining.any { it.isGhost }
        webPool.destroyTab(
            tabId = tabId,
            wasIncognito = closing.incognito,
            anyIncognitoRemaining = anyIncogLeft,
            wasGhost = closing.isGhost,
            anyGhostRemaining = anyGhostLeft,
            hasNormalTabs = remaining.any { !it.incognito && !it.isGhost }
        )

        val nextTabs = remaining.ifEmpty {
            listOf(TabState(url = cur.settings.homepage, title = "New Tab"))
        }
        val nextActive = if (cur.activeTabId == tabId) nextTabs.last().id else cur.activeTabId
        val activeUrl = nextTabs.find { it.id == nextActive }?.url ?: ""
        val host = AdBlockEngine.extractHost(activeUrl)
        _uiState.update {
            it.copy(
                tabs = nextTabs,
                activeTabId = nextActive,
                closedTabsCount = closedStack.size,
                closedTabs = closedTabsNewestFirst(),
                activeSiteAdblockEnabled = adBlock.isActiveForUrl(activeUrl),
                activeSiteWebRtcAllowed = host.isNotEmpty() && host in it.webrtcAllowedDomains,
                activeSiteForceDark = host.isNotEmpty() && host in it.forceDarkDomains,
                activeSiteZoom = it.siteZoom[host] ?: 100
            )
        }
        persist()
    }

    fun reopenClosedTab() {
        reopenClosedTabAt(closedStack.lastIndex)
    }

    fun reopenClosedTabAt(indexFromNewest: Int) {
        if (closedStack.isEmpty()) return
        val stackIndex = closedStack.size - 1 - indexFromNewest
        if (stackIndex !in closedStack.indices) return
        val ct = closedStack.removeAt(stackIndex)
        val tab = TabState(url = ct.url, title = ct.title, pinned = ct.pinned, groupId = ct.groupId, groupName = (ct.groupName as String?) ?: "")
        val host = AdBlockEngine.extractHost(ct.url)
        _uiState.update {
            it.copy(
                tabs = it.tabs + tab,
                activeTabId = tab.id,
                closedTabsCount = closedStack.size,
                closedTabs = closedTabsNewestFirst(),
                activeSiteAdblockEnabled = adBlock.isActiveForUrl(ct.url),
                activeSiteWebRtcAllowed = host.isNotEmpty() && host in it.webrtcAllowedDomains,
                activeSiteForceDark = host.isNotEmpty() && host in it.forceDarkDomains,
                activeSiteZoom = it.siteZoom[host] ?: 100
            )
        }
        persist()
    }

    fun closeOtherTabs(tabId: String) {
        val ids = TabOrganizer.idsToClose(_uiState.value.tabs, tabId, others = true)
        ids.forEach { closeTab(it) }
    }

    fun closeTabsToTheRight(tabId: String) {
        val ids = TabOrganizer.idsToClose(_uiState.value.tabs, tabId, others = false)
        ids.forEach { closeTab(it) }
    }

    fun duplicateTab(tabId: String) {
        val src = _uiState.value.tabs.find { it.id == tabId } ?: return
        val tab = TabState(
            url = src.url,
            title = src.title,
            incognito = src.incognito,
            isGhost = src.isGhost,
            pinned = false,
            groupId = src.groupId,
            groupName = src.groupName
        )
        val host = AdBlockEngine.extractHost(tab.url)
        _uiState.update {
            it.copy(
                tabs = it.tabs + tab,
                activeTabId = tab.id,
                activeSiteAdblockEnabled = adBlock.isActiveForUrl(tab.url),
                activeSiteWebRtcAllowed = host.isNotEmpty() && host in it.webrtcAllowedDomains,
                activeSiteForceDark = host.isNotEmpty() && host in it.forceDarkDomains,
                activeSiteZoom = it.siteZoom[host] ?: 100
            )
        }
        persistSoon()
        webPool.pauseBackgroundTabs(tab.id)
    }

    private fun closedTabsNewestFirst(): List<ClosedTab> = closedStack.toList().asReversed()

    fun togglePinTab(tabId: String) {
        _uiState.update { st ->
            val toggled = st.tabs.map { if (it.id == tabId) it.copy(pinned = !it.pinned) else it }
            val sorted = toggled.filter { it.pinned } + toggled.filterNot { it.pinned }
            st.copy(tabs = sorted)
        }
        persist()
    }

    fun toggleMuteTab(tabId: String) {
        val cur = _uiState.value.tabs.find { it.id == tabId } ?: return
        val nextMuted = !cur.muted
        webPool.setMuted(tabId, nextMuted)
        _uiState.update { st ->
            st.copy(
                tabs = st.tabs.map { if (it.id == tabId) it.copy(muted = nextMuted) else it },
                statusMessage = if (nextMuted) "Tab muted" else "Tab unmuted"
            )
        }
    }

    fun setTabGroup(tabId: String, groupId: String?) {
        _uiState.update { st ->
            st.copy(tabs = st.tabs.map { if (it.id == tabId) it.copy(groupId = groupId) else it })
        }
        persist()
    }

    fun sleepInactiveTabsNow(quiet: Boolean = false): Int {
        val activeId = _uiState.value.activeTabId
        val targets = _uiState.value.tabs.filter { !it.sleeping && it.id != activeId && it.url != "moon://newtab" }
        targets.forEach { webPool.sleepTab(it.id) }
        val ids = targets.map { it.id }.toSet()
        _uiState.update { st ->
            st.copy(
                tabs = st.tabs.map { if (it.id in ids) it.copy(sleeping = true, loading = false) else it },
                statusMessage = if (quiet) st.statusMessage
                    else if (targets.isEmpty()) "No inactive tabs to sleep" else "Put ${targets.size} tab(s) to sleep"
            )
        }
        return targets.size
    }

    fun goBack() { _uiState.value.activeTab?.let { webPool.goBack(it.id) } }
    fun goForward() { _uiState.value.activeTab?.let { webPool.goForward(it.id) } }
    fun reloadOrStop() {
        val t = _uiState.value.activeTab ?: return
        if (t.loading) webPool.stop(t.id) else webPool.reload(t.id)
    }

    // --- v1.1 Page Tools (Zoom, Force Dark, Reader, Translate, Find, Print, Screenshot, Speed Dial) ---

    fun setSiteZoom(zoomPercent: Int) {
        val tab = _uiState.value.activeTab ?: return
        val clamped = zoomPercent.coerceIn(50, 200)
        val host = AdBlockEngine.extractHost(tab.url)
        webPool.setZoom(tab.id, clamped)
        _uiState.update { st ->
            val nextMap = if (!tab.incognito && host.isNotEmpty()) {
                if (clamped == 100) st.siteZoom - host else st.siteZoom + (host to clamped)
            } else st.siteZoom
            st.copy(siteZoom = nextMap, activeSiteZoom = clamped)
        }
        persist()
    }

    fun toggleSiteForceDark() {
        val tab = _uiState.value.activeTab ?: return
        val host = AdBlockEngine.extractHost(tab.url)
        if (host.isEmpty()) return
        val enabled = host !in _uiState.value.forceDarkDomains
        webPool.setForceDark(tab.id, enabled)
        _uiState.update { st ->
            val nextSet = if (enabled) st.forceDarkDomains + host else st.forceDarkDomains - host
            st.copy(
                forceDarkDomains = nextSet,
                activeSiteForceDark = enabled,
                statusMessage = if (enabled) "Force Dark ON for $host" else "Force Dark OFF for $host"
            )
        }
        persist()
    }

    fun toggleReaderMode() {
        val st = _uiState.value
        st.activeTab?.let {
            webPool.toggleReaderMode(it.id, st.settings.readerTheme, st.settings.readerFontSizeSp)
        }
    }

    fun translateCurrentPage() {
        val tab = _uiState.value.activeTab ?: return
        if (!tab.url.startsWith("http://") && !tab.url.startsWith("https://")) return
        if (tab.incognito || tab.isGhost) {
            _uiState.update { it.copy(statusMessage = "Online translation is disabled in Private / Ghost tabs for privacy") }
            return
        }
        val lang = SupportedLanguages.translateTarget(_uiState.value.settings.translateTargetLang)
        val trUrl = "https://translate.google.com/translate?sl=auto&tl=$lang&u=${URLEncoder.encode(tab.url, "UTF-8")}"
        createTab(url = trUrl, incognito = false)
    }

    fun findInPage(query: String) {
        _uiState.value.activeTab?.let { webPool.findInPage(it.id, query) }
    }

    fun findNext(forward: Boolean) {
        _uiState.value.activeTab?.let { webPool.findNext(it.id, forward) }
    }

    fun clearFind() {
        _uiState.value.activeTab?.let { webPool.clearFind(it.id) }
        _uiState.update { it.copy(findActiveOrdinal = 0, findMatchCount = 0) }
    }

    fun printCurrentPage(activity: Activity) {
        _uiState.value.activeTab?.let { webPool.printPage(it.id, activity) }
    }

    fun captureScreenshot(fullPage: Boolean) {
        val tab = _uiState.value.activeTab ?: return
        val ok = webPool.captureScreenshotToGallery(tab.id, fullPage)
        _uiState.update {
            it.copy(
                statusMessage = if (ok) {
                    if (fullPage) "Full-page screenshot saved to Pictures/MoonBrowser"
                    else "Screenshot saved to Pictures/MoonBrowser"
                } else "Screenshot failed"
            )
        }
    }

    fun getCleanActiveUrl(): String {
        val u = _uiState.value.activeTab?.url ?: ""
        return if (u.startsWith("http")) PrivacyUtils.sanitizeNavigationUrl(u, true, true) else u
    }

    fun addSpeedDial(title: String, url: String) {
        val norm = resolveInputToUrl(url)
        val label = title.trim().ifEmpty { AdBlockEngine.extractHost(norm).ifEmpty { norm } }
        _uiState.update { it.copy(speedDial = it.speedDial + SpeedDialItem(title = label, url = norm)) }
        persist()
    }

    fun removeSpeedDial(id: String) {
        _uiState.update { it.copy(speedDial = it.speedDial.filterNot { s -> s.id == id }) }
        persist()
    }

    fun retryDownload(entry: DownloadEntry) {
        if (!TabOrganizer.canRetryDownload(entry.status, entry.url)) return
        try {
            val app = getApplication<Application>()
            val downloadsDir = android.os.Environment.getExternalStoragePublicDirectory(android.os.Environment.DIRECTORY_DOWNLOADS)
            val filename = com.moonbrowser.android.storage.AtomicFiles.uniqueName(
                downloadsDir,
                TabWebViewPool.sanitizeDownloadFilename(entry.filename.ifBlank { "download" })
            )
            val req = DownloadManager.Request(android.net.Uri.parse(entry.url)).apply {
                setTitle(filename)
                setDescription("Downloading via MoonBrowser")
                setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                setDestinationInExternalPublicDir(android.os.Environment.DIRECTORY_DOWNLOADS, filename)
            }
            val id = dm().enqueue(req)
            val next = DownloadEntry(downloadManagerId = id, filename = filename, url = entry.url, ephemeral = entry.ephemeral)
            _uiState.update { st ->
                st.copy(
                    downloads = listOf(next) + st.downloads.filterNot { it.id == entry.id },
                    statusMessage = appString(R.string.download_retrying, filename)
                )
            }
            startDownloadObserver()
            persist()
        } catch (_: Exception) {
            _uiState.update { it.copy(statusMessage = appString(R.string.download_retry_failed)) }
        }
    }

    fun cancelDownload(entry: DownloadEntry) {
        if (entry.downloadManagerId > 0) {
            try {
                val dm = getApplication<Application>().getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
                dm.remove(entry.downloadManagerId)
            } catch (_: Exception) {
            }
        }
        _uiState.update { st ->
            st.copy(downloads = st.downloads.map { if (it.id == entry.id) it.copy(status = "cancelled") else it })
        }
        persist()
    }

    // --- Quick-access downloads (event-driven progress via DownloadManager content observer, no polling) ---
    private val dlHandler = android.os.Handler(android.os.Looper.getMainLooper())
    private var dlObserver: android.database.ContentObserver? = null
    private var dlRefreshPending = false

    private fun dm() = getApplication<Application>().getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager

    private fun startDownloadObserver() {
        if (dlObserver != null) return
        val obs = object : android.database.ContentObserver(dlHandler) {
            override fun onChange(selfChange: Boolean) {
                if (dlRefreshPending) return
                dlRefreshPending = true
                dlHandler.postDelayed({ dlRefreshPending = false; refreshDownloadStatuses(onlyActive = true) }, 300)
            }
        }
        runCatching {
            getApplication<Application>().contentResolver.registerContentObserver(
                android.net.Uri.parse("content://downloads/my_downloads"), true, obs
            )
            dlObserver = obs
        }
    }

    private fun stopDownloadObserver() {
        dlObserver?.let { runCatching { getApplication<Application>().contentResolver.unregisterContentObserver(it) } }
        dlObserver = null
    }

    fun refreshDownloadStatuses(onlyActive: Boolean = false) {
        val ids = _uiState.value.downloads
            .filter { it.downloadManagerId > 0 && (if (onlyActive) it.status == "downloading" else it.status != "cancelled") }
            .map { it.downloadManagerId }.toSet()
        if (ids.isEmpty()) { stopDownloadObserver(); return }
        val found = HashMap<Long, Triple<String, Long, Long>>()
        runCatching {
            dm().query(DownloadManager.Query().setFilterById(*ids.toLongArray()))?.use { c ->
                val iId = c.getColumnIndexOrThrow(DownloadManager.COLUMN_ID)
                val iSt = c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS)
                val iSo = c.getColumnIndexOrThrow(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR)
                val iTot = c.getColumnIndexOrThrow(DownloadManager.COLUMN_TOTAL_SIZE_BYTES)
                while (c.moveToNext()) {
                    val st = when (c.getInt(iSt)) {
                        DownloadManager.STATUS_SUCCESSFUL -> "completed"
                        DownloadManager.STATUS_FAILED -> "failed"
                        else -> "downloading"
                    }
                    found[c.getLong(iId)] = Triple(st, c.getLong(iSo), c.getLong(iTot))
                }
            }
        }
        _uiState.update { st ->
            st.copy(downloads = st.downloads.map { d ->
                if (d.downloadManagerId !in ids || d.status == "cancelled") d
                else found[d.downloadManagerId]?.let { f -> d.copy(status = f.first, receivedBytes = f.second, totalBytes = f.third) }
                    ?: d.copy(status = "missing")
            })
        }
        if (_uiState.value.downloads.none { it.status == "downloading" }) {
            stopDownloadObserver()
        stopLanDiscovery()
            persist()
        } else startDownloadObserver()
    }

    fun openDownload(entryId: String) {
        val d = DownloadHistory.canOpen(_uiState.value.downloads, entryId) ?: return
        val app = getApplication<Application>()
        val uri = runCatching { dm().getUriForDownloadedFile(d.downloadManagerId) }.getOrNull()
        if (uri == null) {
            _uiState.update { st ->
                st.copy(
                    downloads = st.downloads.map { if (it.id == d.id) it.copy(status = "missing") else it },
                    statusMessage = "File is missing or was moved."
                )
            }
            return
        }
        val mime = runCatching { dm().getMimeTypeForDownloadedFile(d.downloadManagerId) }.getOrNull() ?: "*/*"
        val i = android.content.Intent(android.content.Intent.ACTION_VIEW)
            .setDataAndType(uri, mime)
            .addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION or android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { app.startActivity(i) }.onFailure {
            _uiState.update { it.copy(statusMessage = "No app can open this file.") }
        }
    }

    fun showDownloadsFolder() {
        runCatching {
            getApplication<Application>().startActivity(
                android.content.Intent(DownloadManager.ACTION_VIEW_DOWNLOADS).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
            )
        }
    }

    fun copyDownloadUrl(entry: DownloadEntry) {
        val cm = getApplication<Application>().getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
        cm.setPrimaryClip(android.content.ClipData.newPlainText("Download URL", entry.url))
        _uiState.update { it.copy(statusMessage = "Download URL copied") }
    }

    fun removeDownload(entry: DownloadEntry) {
        _uiState.update { st -> st.copy(downloads = st.downloads.filterNot { it.id == entry.id }) }
        persist()
    }

    fun clearCompletedDownloads() {
        _uiState.update { st -> st.copy(downloads = st.downloads.filter { it.status == "downloading" }) }
        persist()
    }

    // --- HTTPS-only prompt actions ---

    fun proceedHttpWarning() {
        val warn = _uiState.value.httpsWarning ?: return
        httpAllowedHosts.add(warn.host)
        _uiState.update { it.copy(httpsWarning = null) }
        webPool.navigate(warn.tabId, warn.url)
    }

    fun upgradeHttpsWarning() {
        val warn = _uiState.value.httpsWarning ?: return
        val upgraded = warn.url.replaceFirst(Regex("^http://", RegexOption.IGNORE_CASE), "https://")
        _uiState.update { it.copy(httpsWarning = null) }
        webPool.navigate(warn.tabId, upgraded)
    }

    fun dismissHttpsWarning() { _uiState.update { it.copy(httpsWarning = null) } }

    // --- Moon SafeGuard prompt actions ---

    fun proceedSafeGuardWarning() {
        val warn = _uiState.value.safeGuardWarning ?: return
        safeGuardAllowedHosts.add(warn.host)
        _uiState.update { it.copy(safeGuardWarning = null) }
        webPool.navigate(warn.tabId, warn.url)
    }

    fun dismissSafeGuardWarning() {
        val tab = _uiState.value.activeTab
        _uiState.update { it.copy(safeGuardWarning = null) }
        if (tab != null) {
            if (tab.canGoBack) webPool.goBack(tab.id) else navigate("moon://newtab")
        }
    }

    // --- Ad Blocker & Settings ---

    fun toggleSiteAdblock() {
        val tab = _uiState.value.activeTab ?: return
        val host = AdBlockEngine.extractHost(tab.url)
        if (host.isEmpty()) return
        val active = adBlock.toggleDomain(host)
        _uiState.update {
            it.copy(
                activeSiteAdblockEnabled = active,
                statusMessage = if (active) "Shields UP for $host" else "Shields DOWN for $host"
            )
        }
        persist()
        webPool.refreshDocumentStartScripts(tab.id)
    }

    fun toggleSiteWebRtc() {
        val tab = _uiState.value.activeTab ?: return
        val host = AdBlockEngine.extractHost(tab.url)
        if (host.isEmpty()) return
        val nextAllowed = host !in _uiState.value.webrtcAllowedDomains
        _uiState.update { st ->
            val nextSet = if (nextAllowed) st.webrtcAllowedDomains + host else st.webrtcAllowedDomains - host
            st.copy(
                webrtcAllowedDomains = nextSet,
                activeSiteWebRtcAllowed = nextAllowed,
                statusMessage = if (nextAllowed) "WebRTC allowed for $host" else "WebRTC blocked for $host"
            )
        }
        persist()
        webPool.refreshDocumentStartScripts(tab.id)
    }

    /** Saves settings without the "Settings saved" snackbar (used for live opt-in toggles). */
    private var previousBackgroundPlayback = initialPersisted.settings.backgroundPlaybackEnabled

    // --- Opt-in background playback (no work is done while the setting is off) ---

    private var backgroundPlaybackStoppedByUser = false

    fun onAppBackgrounded(context: android.content.Context) {
        persistBlocking()
        val st = _uiState.value
        if (!st.settings.backgroundPlaybackEnabled) {
            webPool.pauseAllTimers()
            return
        }
        val tab = st.activeTab ?: return
        if (backgroundPlaybackStoppedByUser) return
        if (!BackgroundPlayback.shouldRunService(true, true, tab.url)) return
        webPool.keepTabRunning(tab.id)
        webPool.runJsOnTab(tab.id, BackgroundPlayback.VISIBILITY_SHIM_JS)
        BackgroundPlaybackService.start(context, tab.title.ifBlank { tab.url })
    }

    fun onAppForegrounded(context: android.content.Context) {
        _uiState.value.activeTabId.takeIf { it.isNotEmpty() }?.let { webPool.pauseBackgroundTabs(it) }
        if (!previousBackgroundPlayback && !backgroundPlaybackStoppedByUser) return
        backgroundPlaybackStoppedByUser = false
        BackgroundPlaybackService.stop(context)
    }

    fun onBackgroundPlaybackStoppedByUser(context: android.content.Context) {
        backgroundPlaybackStoppedByUser = true
        BackgroundPlaybackService.stop(context)
        _uiState.value.activeTab?.let {
            webPool.runJsOnTab(it.id, BackgroundPlayback.REMOVE_SHIM_JS)
            webPool.runJsOnTab(it.id, BackgroundPlayback.PAUSE_MEDIA_JS)
        }
    }

    fun updateSettingsQuietly(newSettings: BrowserSettings) = updateSettings(newSettings, quiet = true)

    fun updateSettings(newSettings: BrowserSettings, quiet: Boolean = false) {
        val previousSettings = _uiState.value.settings
        val migrated = newSettings.copy(v11Migrated = true)
        adBlock.enabled = migrated.adblockEnabled
        val listsChanged = adBlock.updateCategoryFlags(
            annoyances = migrated.annoyancesEnabled,
            easyPrivacy = migrated.easyPrivacyEnabled,
            privacyLists = migrated.privacyListsEnabled,
            cookieBanners = migrated.cookieBannersEnabled
        )
        // Only touch ProxyController when the proxy settings changed (or an active override must be cleared).
        // Calling it on every Settings toggle starts WebView synchronously on the main thread and can ANR.
        if (TabWebViewPool.proxyUpdateNeeded(
                previousSettings.proxyMode, previousSettings.proxyHost, previousSettings.proxyPort,
                migrated.proxyMode, migrated.proxyHost, migrated.proxyPort,
                webPool.isProxyOverrideActive()
            )
        ) {
            webPool.applyProxyOverride(migrated.proxyMode, migrated.proxyHost, migrated.proxyPort)
        }
        _uiState.update {
            it.copy(
                settings = migrated,
                adblockMeta = adBlock.meta,
                activeSiteAdblockEnabled = adBlock.isActiveForUrl(it.activeTab?.url ?: ""),
                statusMessage = if (quiet) it.statusMessage else "Settings saved"
            )
        }
        persist()
        val bgChanged = previousBackgroundPlayback != migrated.backgroundPlaybackEnabled
        previousBackgroundPlayback = migrated.backgroundPlaybackEnabled
        webPool.refreshDocumentStartScripts(null)
        if (previousSettings.perSiteControlsEnabled != migrated.perSiteControlsEnabled ||
            previousSettings.blockSiteNotificationsByDefault != migrated.blockSiteNotificationsByDefault ||
            previousSettings.blockAutoplaySound != migrated.blockAutoplaySound && migrated.perSiteControlsEnabled
        ) {
            webPool.reapplySiteControls(reloadAll = true)
        }
        if (previousSettings.lanSyncEnabled && !migrated.lanSyncEnabled) {
            stopLanSyncHost()
        }
        if (bgChanged) {
            val js = if (migrated.backgroundPlaybackEnabled) BackgroundPlayback.VISIBILITY_SHIM_JS else BackgroundPlayback.REMOVE_SHIM_JS
            _uiState.value.tabs.forEach { webPool.runJsOnTab(it.id, js) }
            if (!migrated.backgroundPlaybackEnabled) BackgroundPlaybackService.stop(getApplication())
        }
        checkGhostProxyNow(tryDefaultOrbot = false)
        if (listsChanged && adBlock.hasMissingEnabledLists()) {
            viewModelScope.launch {
                val meta = adBlock.updateListsOnline()
                _uiState.update { it.copy(adblockMeta = meta) }
            }
        }
    }

    fun refreshAdblockListsNow() {
        viewModelScope.launch {
            _uiState.update { it.copy(statusMessage = "Updating filter lists...") }
            val meta = adBlock.updateListsOnline()
            if (_uiState.value.settings.proxyMode == "off") {
                safeGuard.updateOpenPhishOnline()
            } else {
                safeGuard.reloadFromDisk()
            }
            _uiState.update {
                it.copy(adblockMeta = meta, statusMessage = "Updated (${meta.totalRules} rules)")
            }
        }
    }

    // --- Bookmarks & History ---

    fun toggleBookmarkCurrent() {
        val tab = _uiState.value.activeTab ?: return
        if (tab.url.isBlank() || tab.url == "moon://newtab") return
        _uiState.update { st ->
            val exists = st.bookmarks.any { it.url == tab.url }
            val next = if (exists) {
                st.bookmarks.filterNot { it.url == tab.url }
            } else {
                listOf(Bookmark(title = tab.title.ifBlank { tab.url }, url = tab.url)) + st.bookmarks
            }
            st.copy(bookmarks = next, statusMessage = if (exists) "Bookmark removed" else "Bookmarked")
        }
        persist()
    }

    fun deleteBookmark(id: String) {
        _uiState.update { it.copy(bookmarks = it.bookmarks.filterNot { b -> b.id == id }) }
        persist()
    }

    fun clearHistory() {
        _uiState.update { it.copy(history = emptyList(), statusMessage = "History cleared") }
        persist()
    }

    // --- Password Vault + On-Demand HIBP Breach Check ---

    fun createVault(masterPassword: String, onError: (String) -> Unit) {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.Default) { vault.create(masterPassword) }
                refreshVaultState("Vault created & unlocked")
                savePendingPasswordIfReady()
            } catch (e: Exception) {
                onError(e.message ?: "Failed to create vault")
            }
        }
    }

    fun unlockVault(masterPassword: String, onError: (String) -> Unit) {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.Default) { vault.unlock(masterPassword) }
                refreshVaultState("Vault unlocked")
                savePendingPasswordIfReady()
            } catch (e: Exception) {
                onError(e.message ?: "Incorrect password")
            }
        }
    }

    fun finalizeBiometricUnlock(cipher: Cipher, onError: (String) -> Unit) {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.Default) { vault.finalizeBiometricUnlock(cipher) }
                refreshVaultState("Unlocked with biometrics")
                savePendingPasswordIfReady()
            } catch (e: Exception) {
                onError(e.message ?: "Biometric unlock failed")
            }
        }
    }

    fun finalizeEnableBiometric(cipher: Cipher) {
        try {
            vault.finalizeEnableBiometric(cipher)
            refreshVaultState("Biometric unlock enabled")
        } catch (e: Exception) {
            _uiState.update { it.copy(statusMessage = e.message ?: "Failed to enable biometrics") }
        }
    }

    fun disableBiometric() {
        vault.disableBiometric()
        refreshVaultState("Biometric unlock disabled")
    }

    fun lockVault() {
        vault.lock()
        _uiState.update { it.copy(breachCounts = emptyMap()) }
        refreshVaultState("Vault locked")
    }

    fun upsertVaultEntry(
        id: String?,
        origin: String,
        username: String,
        password: String,
        notes: String,
        totpSecret: String = ""
    ) {
        try {
            vault.upsertEntry(id, origin, username, password, notes, totpSecret)
            refreshVaultState("Saved to vault")
        } catch (e: Exception) {
            _uiState.update { it.copy(statusMessage = e.message) }
        }
    }

    fun deleteVaultEntry(id: String) {
        try {
            vault.deleteEntry(id)
            refreshVaultState("Entry deleted")
        } catch (e: Exception) {
            _uiState.update { it.copy(statusMessage = e.message) }
        }
    }

    fun autofillEntry(entry: VaultEntry) {
        val tab = _uiState.value.activeTab ?: return
        webPool.autofill(tab.id, entry.username, entry.password)
        _uiState.update { it.copy(statusMessage = "Autofilled ${entry.domain}") }
    }

    fun checkEntryBreach(entry: VaultEntry) {
        viewModelScope.launch {
            try {
                val count = PrivacyUtils.checkPasswordBreachHibp(entry.password)
                if (vault.isUnlocked) {
                    try { vault.setEntryBreach(entry.id, count.toLong()) } catch (_: Exception) {}
                }
                refreshVaultState(
                    if (count > 0) "Warning: Found in $count breaches!" else "Password safe (0 breaches)"
                )
            } catch (e: Exception) {
                _uiState.update { it.copy(statusMessage = "Breach check failed: ${e.message}") }
            }
        }
    }

    fun checkAllEntryBreaches() {
        val entries = _uiState.value.vaultEntries
        if (entries.isEmpty()) return
        viewModelScope.launch {
            _uiState.update { it.copy(statusMessage = "Checking ${entries.size} password(s) via HIBP k-anonymity...") }
            var breached = 0
            for (entry in entries) {
                try {
                    val count = PrivacyUtils.checkPasswordBreachHibp(entry.password)
                    if (count > 0) breached++
                    if (vault.isUnlocked) {
                        try { vault.setEntryBreach(entry.id, count.toLong()) } catch (_: Exception) {}
                    }
                } catch (_: Exception) {
                }
            }
            refreshVaultState(
                if (breached > 0) "Breach alert: $breached password(s) compromised!" else "All checked passwords safe (0 breaches)"
            )
        }
    }

    fun savePendingPasswordIfReady() {
        val pending = _uiState.value.pendingSavePassword ?: return
        if (!vault.isUnlocked) return
        vault.upsertEntry(null, pending.origin, pending.username, pending.password)
        _uiState.update { it.copy(pendingSavePassword = null) }
        refreshVaultState("Login saved for ${pending.domain}")
    }

    fun dismissPendingPassword() { _uiState.update { it.copy(pendingSavePassword = null) } }

    fun exportVaultJson(exportPassword: String, onDone: (Result<String>) -> Unit) {
        viewModelScope.launch {
            val res = withContext(Dispatchers.Default) {
                runCatching { vault.exportEncryptedJson(exportPassword) }
            }
            onDone(res)
        }
    }

    fun importVaultJson(rawJson: String, importPassword: String, onDone: (Result<Int>) -> Unit) {
        viewModelScope.launch {
            val res = withContext(Dispatchers.Default) {
                runCatching { vault.importEncryptedJson(rawJson, importPassword) }
            }
            if (res.isSuccess) refreshVaultState("Imported ${res.getOrNull()} entries")
            onDone(res)
        }
    }

    fun consumeStatusMessage() { _uiState.update { it.copy(statusMessage = null) } }

    fun setPendingSyncCode(code: String) {
        _uiState.update { it.copy(pendingSyncCode = code.trim(), lastSyncSummary = null) }
    }

    fun clearPendingSyncCode() {
        _uiState.update { it.copy(pendingSyncCode = null) }
    }

    fun setLanDiscoveryEnabled(enabled: Boolean) {
        val store = LocalSyncPeerStore.setLanDiscoveryEnabled(getApplication(), enabled)
        _uiState.update { it.copy(pairedSyncPeers = store.peers, lanDiscoveryEnabled = store.lanDiscoveryEnabled) }
        if (enabled) startLanDiscoveryIfEnabled() else stopLanDiscovery()
    }

    fun startLanDiscoveryIfEnabled() {
        val store = LocalSyncPeerStore.load(getApplication())
        _uiState.update { it.copy(pairedSyncPeers = store.peers, lanDiscoveryEnabled = store.lanDiscoveryEnabled) }
        if (!store.lanDiscoveryEnabled) {
            stopLanDiscovery()
            return
        }
        stopLanDiscovery()
        val session = LanDiscoverySession(
            localDeviceId = store.localDeviceId,
            peers = store.peers,
            onPeersChanged = { map ->
                _uiState.update { it.copy(discoveredLanPeers = map) }
            }
        )
        lanDiscoverySession = session
        session.start()
        _uiState.update { it.copy(lanDiscoveryActive = true) }
    }

    fun stopLanDiscovery() {
        lanDiscoverySession?.stop()
        lanDiscoverySession = null
        _uiState.update { it.copy(lanDiscoveryActive = false, discoveredLanPeers = emptyMap()) }
    }

    fun forgetPairedSyncPeer(deviceId: String) {
        val store = LocalSyncPeerStore.forgetPeer(getApplication(), deviceId)
        _uiState.update { st ->
            st.copy(
                pairedSyncPeers = store.peers,
                discoveredLanPeers = st.discoveredLanPeers - deviceId,
                statusMessage = "Paired device forgotten"
            )
        }
        if (store.lanDiscoveryEnabled && lanDiscoverySession != null) {
            startLanDiscoveryIfEnabled()
        }
    }

    fun resyncWithDiscoveredPeer(
        peer: DiscoveredLanPeer,
        includeBookmarks: Boolean,
        includePasswords: Boolean,
        includeTabs: Boolean
    ) {
        if (peer.syncPort <= 0) {
            val msg = "Open Local Wi-Fi Sync on " + peer.deviceName + " and tap Re-Sync to open its port."
            _uiState.update { it.copy(lastSyncSummary = msg, statusMessage = msg) }
            return
        }
        val store = LocalSyncPeerStore.load(getApplication())
        val saved = store.peers.firstOrNull { it.deviceId == peer.deviceId } ?: run {
            val msg = "Paired device key not found."
            _uiState.update { it.copy(lastSyncSummary = msg, statusMessage = msg) }
            return
        }
        val keyBytes = try { java.util.Base64.getUrlDecoder().decode(saved.sharedKeyB64) } catch (_: Exception) { ByteArray(0) }
        if (keyBytes.size != 32) {
            val msg = "Invalid saved sync key."
            _uiState.update { it.copy(lastSyncSummary = msg, statusMessage = msg) }
            return
        }
        val target = ParsedPairingTarget(
            ip = peer.lanIp,
            port = peer.syncPort,
            keyBytes = keyBytes,
            token = store.localDeviceId
        )
        executeLocalWifiSync(target, includeBookmarks, includePasswords, includeTabs, rememberPeer = true)
    }

    fun performLocalWifiSync(
        pairingInput: String,
        includeBookmarks: Boolean,
        includePasswords: Boolean,
        includeTabs: Boolean,
        rememberPeer: Boolean = false
    ) {
        val parsed = LocalWifiSync.parsePairingInput(pairingInput).getOrElse { err ->
            _uiState.update { it.copy(lastSyncSummary = err.message, statusMessage = err.message) }
            return
        }
        executeLocalWifiSync(parsed, includeBookmarks, includePasswords, includeTabs, rememberPeer)
    }

    private fun executeLocalWifiSync(
        parsed: ParsedPairingTarget,
        includeBookmarks: Boolean,
        includePasswords: Boolean,
        includeTabs: Boolean,
        rememberPeer: Boolean
    ) {
        if (includePasswords && !vault.isUnlocked) {
            val msg = "Unlock your Password Vault first to sync passwords."
            _uiState.update { it.copy(lastSyncSummary = msg, statusMessage = msg) }
            return
        }
        val st = _uiState.value
        val localDeviceId = LocalSyncPeerStore.load(getApplication()).localDeviceId
        val keyCopyForRemember = if (rememberPeer) parsed.keyBytes.copyOf() else null
        val outgoing = SyncBundleDto(
            version = 1,
            deviceId = localDeviceId,
            deviceName = "MoonBrowser Android",
            bookmarks = if (includeBookmarks) {
                st.bookmarks
                    .filter { it.url.startsWith("http://") || it.url.startsWith("https://") }
                    .map { SyncBookmarkDto(it.title, it.url, it.createdAt) }
            } else emptyList(),
            passwords = if (includePasswords && vault.isUnlocked) {
                try { vault.listEntries() } catch (_: Exception) { emptyList() }
            } else emptyList(),
            tabs = if (includeTabs) {
                st.tabs
                    .filter { !it.incognito && !it.isGhost && (it.url.startsWith("http://") || it.url.startsWith("https://")) }
                    .map { SyncTabDto(it.title, it.url) }
            } else emptyList()
        )
        _uiState.update { it.copy(syncingWifi = true, lastSyncSummary = null) }
        viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                LocalWifiSync.exchangeEncrypted(parsed, outgoing)
            }
            res.onSuccess { incoming ->
                var bmAdded = 0
                var pwdAdded = 0
                var tabsAdded = 0

                if (includeBookmarks && incoming.bookmarks.isNotEmpty()) {
                    val cur = _uiState.value.bookmarks.toMutableList()
                    val existingUrls = cur.map { it.url.lowercase() }.toMutableSet()
                    for (b in incoming.bookmarks) {
                        val u = b.url.trim()
                        if (!(u.startsWith("http://") || u.startsWith("https://")) || TabWebViewPool.isBlockedScheme(u)) continue
                        if (existingUrls.add(u.lowercase())) {
                            cur.add(Bookmark(title = b.title.ifBlank { u }, url = u, createdAt = if (b.createdAt > 0) b.createdAt else System.currentTimeMillis() / 1000L))
                            bmAdded++
                        }
                    }
                    if (bmAdded > 0) _uiState.update { it.copy(bookmarks = cur) }
                }

                if (includePasswords && vault.isUnlocked && incoming.passwords.isNotEmpty()) {
                    try {
                        pwdAdded = vault.mergeEntries(incoming.passwords)
                    } catch (_: Exception) {}
                }

                if (includeTabs && incoming.tabs.isNotEmpty()) {
                    val curTabs = _uiState.value.tabs.toMutableList()
                    val existingTabUrls = curTabs.filter { !it.incognito && !it.isGhost }.map { it.url.lowercase() }.toMutableSet()
                    for (t in incoming.tabs) {
                        val u = t.url.trim()
                        if (!(u.startsWith("http://") || u.startsWith("https://")) || TabWebViewPool.isBlockedScheme(u)) continue
                        if (existingTabUrls.add(u.lowercase())) {
                            // Add synced tabs as sleeping/lazy so zero extra WebView RAM is allocated until tapped
                            curTabs.add(TabState(url = u, title = t.title.ifBlank { u }, sleeping = true))
                            tabsAdded++
                        }
                    }
                    if (tabsAdded > 0) _uiState.update { it.copy(tabs = curTabs) }
                }

                if (rememberPeer && keyCopyForRemember != null) {
                    val updatedStore = LocalSyncPeerStore.upsertPeer(
                        getApplication(),
                        incoming.deviceId,
                        incoming.deviceName,
                        keyCopyForRemember
                    )
                    keyCopyForRemember.fill(0)
                    _uiState.update { it.copy(pairedSyncPeers = updatedStore.peers) }
                }
                if (bmAdded > 0 || tabsAdded > 0) persist()
                val summary = "Synced over local Wi-Fi (+$bmAdded bookmarks, +$pwdAdded passwords, +$tabsAdded tabs)"
                refreshVaultState(summary)
                _uiState.update { it.copy(syncingWifi = false, pendingSyncCode = null, lastSyncSummary = summary) }
            }.onFailure { err ->
                keyCopyForRemember?.fill(0)
                val msg = err.message ?: "Local Wi-Fi sync failed"
                _uiState.update { it.copy(syncingWifi = false, lastSyncSummary = msg, statusMessage = msg) }
            }
        }
    }

    fun getMemorySummaryMb(): Pair<Int, Int> {
        val rt = Runtime.getRuntime()
        val usedMb = ((rt.totalMemory() - rt.freeMemory()) / (1024 * 1024)).toInt()
        val liveTabs = webPool.activeWebViewCount()
        return usedMb to liveTabs
    }

    private fun refreshVaultState(msg: String? = null) {
        val list = if (vault.isUnlocked) vault.listEntries() else emptyList()
        val persistedBreaches = list.mapNotNull { e -> e.breachedCount?.let { e.id to it } }.toMap()
        _uiState.update {
            it.copy(
                vaultInitialized = vault.isInitialized,
                vaultUnlocked = vault.isUnlocked,
                vaultBiometricEnabled = vault.isBiometricEnabled,
                vaultEntries = list,
                breachCounts = persistedBreaches,
                statusMessage = msg ?: it.statusMessage
            )
        }
    }

    // --- WebTabCallbacks ---

    override fun onPageStarted(tabId: String, url: String) {
        val host = AdBlockEngine.extractHost(url)
        _uiState.update { st ->
            val isActive = st.activeTabId == tabId
            st.copy(
                tabs = st.tabs.map {
                    if (it.id == tabId) it.copy(
                        url = url,
                        loading = true,
                        progress = 10,
                        blockedCount = 0,
                        adsBlocked = 0,
                        trackersBlocked = 0,
                        fingerprintersBlocked = 0,
                        cookieBannersBlocked = 0
                    ) else it
                },
                activeSiteAdblockEnabled = if (isActive) adBlock.isActiveForUrl(url) else st.activeSiteAdblockEnabled,
                activeSiteWebRtcAllowed = if (isActive) (host.isNotEmpty() && host in st.webrtcAllowedDomains) else st.activeSiteWebRtcAllowed,
                activeSiteForceDark = if (isActive) (host.isNotEmpty() && host in st.forceDarkDomains) else st.activeSiteForceDark,
                activeSiteZoom = if (isActive) (st.siteZoom[host] ?: 100) else st.activeSiteZoom
            )
        }
    }

    override fun onPageFinished(tabId: String, url: String, title: String, canGoBack: Boolean, canGoForward: Boolean) {
        val tab = _uiState.value.tabs.find { it.id == tabId }
        _uiState.update { st ->
            val nextHistory = if (tab != null && !tab.incognito && (url.startsWith("http://") || url.startsWith("https://"))) {
                if (st.history.firstOrNull()?.url == url) st.history
                else (listOf(HistoryEntry(title = title, url = url)) + st.history).take(1000)
            } else st.history

            st.copy(
                tabs = st.tabs.map {
                    if (it.id == tabId) it.copy(
                        url = url,
                        title = title,
                        loading = false,
                        progress = 100,
                        canGoBack = canGoBack,
                        canGoForward = canGoForward
                    ) else it
                },
                history = nextHistory
            )
        }
        persist()
    }

    override fun onProgressChanged(tabId: String, progress: Int) {
        _uiState.update { st ->
            st.copy(tabs = st.tabs.map { if (it.id == tabId) it.copy(progress = progress) else it })
        }
    }

    private var fullscreenTabId: String? = null
    private var fullscreenCallback: WebChromeClient.CustomViewCallback? = null
    private val _fullscreenCustomView = MutableStateFlow<View?>(null)
    val fullscreenCustomView: StateFlow<View?> = _fullscreenCustomView.asStateFlow()

    override fun onShowCustomView(tabId: String, view: View, callback: WebChromeClient.CustomViewCallback) {
        if (_uiState.value.activeTabId != tabId) {
            try { callback.onCustomViewHidden() } catch (_: Throwable) {}
            return
        }
        val prevCb = fullscreenCallback
        if (prevCb != null && prevCb !== callback) {
            try { prevCb.onCustomViewHidden() } catch (_: Throwable) {}
        }
        fullscreenTabId = tabId
        fullscreenCallback = callback
        _fullscreenCustomView.value = view
    }

    override fun onHideCustomView(tabId: String) {
        if (fullscreenTabId == null || fullscreenTabId == tabId) {
            val cb = fullscreenCallback
            fullscreenCallback = null
            fullscreenTabId = null
            _fullscreenCustomView.value = null
            if (cb != null) {
                try { cb.onCustomViewHidden() } catch (_: Throwable) {}
            }
        }
    }

    fun exitFullscreenCustomView() {
        val cb = fullscreenCallback
        fullscreenCallback = null
        fullscreenTabId = null
        _fullscreenCustomView.value = null
        if (cb != null) {
            try { cb.onCustomViewHidden() } catch (_: Throwable) {}
        }
    }

    override fun onTitleChanged(tabId: String, title: String) {
        _uiState.update { st ->
            st.copy(tabs = st.tabs.map { if (it.id == tabId) it.copy(title = title) else it })
        }
    }

    override fun onResourceBlocked(tabId: String, category: BlockCategory) {
        _uiState.update { st ->
            st.copy(
                tabs = st.tabs.map {
                    if (it.id != tabId) it else when (category) {
                        BlockCategory.AD -> it.copy(blockedCount = it.blockedCount + 1, adsBlocked = it.adsBlocked + 1)
                        BlockCategory.TRACKER -> it.copy(blockedCount = it.blockedCount + 1, trackersBlocked = it.trackersBlocked + 1)
                        BlockCategory.FINGERPRINTER -> it.copy(blockedCount = it.blockedCount + 1, fingerprintersBlocked = it.fingerprintersBlocked + 1)
                        BlockCategory.COOKIE_BANNER -> it.copy(blockedCount = it.blockedCount + 1, cookieBannersBlocked = it.cookieBannersBlocked + 1)
                    }
                }
            )
        }
    }

    override fun onHttpsBlocked(tabId: String, url: String, host: String) {
        _uiState.update { it.copy(httpsWarning = HttpsWarningPrompt(tabId, url, host)) }
    }

    override fun onSafeGuardBlocked(tabId: String, url: String, host: String, hit: SafeGuardHit) {
        _uiState.update {
            it.copy(
                safeGuardWarning = SafeGuardWarningPrompt(
                    tabId = tabId,
                    url = url,
                    host = host,
                    kind = hit.kind,
                    title = hit.title,
                    detail = hit.detail,
                    code = hit.code
                )
            )
        }
    }

    override fun onTabUnresponsive(tabId: String, url: String, title: String) {
        _uiState.update {
            it.copy(tabHangWarning = TabHangPrompt(tabId, url, title, "hung"))
        }
    }

    override fun onTabResponsive(tabId: String) {
        _uiState.update { st ->
            if (st.tabHangWarning?.tabId == tabId && st.tabHangWarning.kind == "hung") {
                st.copy(tabHangWarning = null)
            } else st
        }
    }

    override fun onPopupTabRequested(openerTabId: String): String? {
        val opener = _uiState.value.tabs.find { it.id == openerTabId } ?: return null
        val tab = TabState(
            url = "about:blank",
            title = "Loading…",
            incognito = opener.incognito || opener.isGhost,
            isGhost = opener.isGhost,
            sleeping = false
        )
        _uiState.update {
            it.copy(tabs = it.tabs + tab, activeTabId = tab.id, httpsWarning = null, safeGuardWarning = null)
        }
        return tab.id
    }

    override fun onPopupCloseRequested(tabId: String) {
        if (_uiState.value.tabs.any { it.id == tabId }) closeTab(tabId)
    }

    override fun onTabRendererCrashed(tabId: String, url: String, title: String) {
        autosaveSessionIfDirty(force = true)
        _uiState.update {
            it.copy(tabHangWarning = TabHangPrompt(tabId, url, title, "crashed"))
        }
    }

    override fun onLoginDetected(tabId: String, incognito: Boolean, origin: String, username: String, password: String) {
        if (incognito) return
        if (vault.hasExactCredential(origin, username, password)) return
        val domain = VaultManager.normalizeDomain(origin)
        _uiState.update {
            it.copy(pendingSavePassword = PendingSavePassword(origin, domain, username, password))
        }
    }

    override fun onAutofillRequested(tabId: String, origin: String) {
        if (!vault.isUnlocked) return
        val match = vault.findForOrigin(origin).firstOrNull() ?: return
        webPool.autofill(tabId, match.username, match.password)
    }

    override fun onDownloadStarted(downloadId: Long, filename: String, url: String, tabId: String) {
        _uiState.update { st ->
            val tab = st.tabs.firstOrNull { it.id == tabId }
            val ephemeral = tab == null || tab.incognito || tab.isGhost
            val entry = DownloadEntry(downloadManagerId = downloadId, filename = filename, url = url, ephemeral = ephemeral)
            st.copy(
                downloads = (listOf(entry) + st.downloads).take(DownloadHistory.MAX),
                statusMessage = "Downloading $filename"
            )
        }
        startDownloadObserver()
    }

    override fun onFindMatches(activeOrdinal: Int, count: Int) {
        _uiState.update { it.copy(findActiveOrdinal = activeOrdinal, findMatchCount = count) }
    }

    override fun isHttpsOnlyEnabled(): Boolean = _uiState.value.settings.httpsOnly
    override fun isHttpHostAllowed(host: String): Boolean = httpAllowedHosts.contains(host)
    override fun isSafeGuardHostAllowed(host: String): Boolean = safeGuardAllowedHosts.contains(host)
    override fun isDirectConnectionMode(): Boolean = _uiState.value.settings.proxyMode == "off"
    override fun isFingerprintingProtected(): Boolean = _uiState.value.settings.fingerprintingProtection
    override fun isCookieBannerBlockingEnabled(): Boolean = _uiState.value.settings.cookieBannersEnabled
    override fun isTrackingParamStripEnabled(): Boolean = _uiState.value.settings.stripTrackingParams
    override fun isAmpRedirectEnabled(): Boolean = _uiState.value.settings.redirectAmp
    override fun isAutoplayBlocked(): Boolean = _uiState.value.settings.blockAutoplaySound

    override fun siteControlRules(): SiteControlRules {
        val st = _uiState.value
        if (!st.settings.perSiteControlsEnabled) return SiteControlRules()
        return SiteControlRules(
            enabled = true,
            blockNotificationsByDefault = st.settings.blockSiteNotificationsByDefault,
            jsDisabledDomains = st.jsDisabledDomains,
            autoplayBlockedDomains = st.autoplayBlockedDomains,
            autoplayAllowedDomains = st.autoplayAllowedDomains,
            notificationsAllowedDomains = st.notificationsAllowedDomains,
            notificationsBlockedDomains = st.notificationsBlockedDomains,
            siteZoomLevels = st.settings.siteZoomLevels
        )
    }
    override fun isHoverConverterEnabled(): Boolean = _uiState.value.settings.hoverConverterEnabled
    override fun isForceDarkForHost(host: String): Boolean = host in _uiState.value.forceDarkDomains
    override fun getZoomForHost(host: String): Int = _uiState.value.siteZoom[host] ?: 100
    override fun isTabMuted(tabId: String): Boolean = _uiState.value.tabs.find { it.id == tabId }?.muted == true
    override fun isGhostProxyReady(): Boolean = _uiState.value.ghostProxyReady
    override fun webrtcAllowedDomains(): Set<String> = _uiState.value.webrtcAllowedDomains
    override fun sessionFarbleSeed(): Int = farbleSeed
    override fun isBackgroundPlaybackEnabled(): Boolean = _uiState.value.settings.backgroundPlaybackEnabled
    override fun isKeepLinksInBrowser(): Boolean = _uiState.value.settings.keepLinksInBrowser
    override fun isHideOpenInAppBanners(): Boolean = _uiState.value.settings.hideOpenInAppBanners
    override fun isUserscriptsEnabled(): Boolean = _uiState.value.settings.userscriptsEnabled
    override fun isMobileDevToolsEnabled(): Boolean = _uiState.value.settings.mobileDevToolsEnabled

    override fun onConsoleLog(tabId: String, entry: ConsoleLogEntry) {
        if (!_uiState.value.settings.mobileDevToolsEnabled) return
        devToolsStore.recordConsole(tabId, entry)
    }

    override fun onNetworkRequest(tabId: String, entry: NetworkLogEntry) {
        if (!_uiState.value.settings.mobileDevToolsEnabled) return
        devToolsStore.recordNetwork(tabId, entry)
    }


    // --- Wave 2: localized status messages (only used by opt-in Wave 2 features) ---
    private fun appString(resId: Int, vararg args: Any): String = try {
        getApplication<Application>().getString(resId, *args)
    } catch (_: Throwable) {
        ""
    }

    // --- Wave 2: tab groups, reordering, pinned tabs (only reachable while tabGroupsEnabled) ---
    private fun updateTabsOrganized(transform: (List<TabState>) -> List<TabState>) {
        if (!_uiState.value.settings.tabGroupsEnabled) return
        _uiState.update { st -> st.copy(tabs = transform(st.tabs)) }
        persist()
    }

    fun setTabPinned(tabId: String, pinned: Boolean) =
        updateTabsOrganized { TabOrganizer.setPinned(it, tabId, pinned) }

    fun moveTab(tabId: String, delta: Int) =
        updateTabsOrganized { TabOrganizer.move(it, tabId, delta) }

    fun assignTabGroup(tabId: String, groupName: String) =
        updateTabsOrganized { TabOrganizer.assignGroup(it, tabId, groupName) }

    fun renameTabGroup(oldName: String, newName: String) =
        updateTabsOrganized { TabOrganizer.renameGroup(it, oldName, newName) }

    fun ungroupTabs(groupName: String) =
        updateTabsOrganized { TabOrganizer.ungroup(it, groupName) }

    // --- Wave 2: one-tap in-place page translation (only while pageTranslateEnabled) ---
    private var translatingTabId: String? = null

    fun togglePageTranslation() {
        val st = _uiState.value
        if (!st.settings.pageTranslateEnabled) return
        val tab = st.activeTab ?: return
        if (tab.incognito || tab.isGhost) {
            _uiState.update { it.copy(statusMessage = appString(R.string.translate_blocked_private)) }
            return
        }
        if (!PageTranslator.canTranslateTab(tab.url, tab.incognito, tab.isGhost)) return
        if (translatingTabId == tab.id) return
        translatingTabId = tab.id
        webPool.evaluateJsForResult(tab.id, PageTranslator.COLLECT_OR_RESTORE_JS) { raw ->
            when (val res = PageTranslator.parseCollectResult(raw)) {
                is PageTranslator.CollectResult.Restored -> {
                    translatingTabId = null
                    _uiState.update { it.copy(statusMessage = appString(R.string.translate_restored)) }
                }
                is PageTranslator.CollectResult.Collected -> {
                    if (res.texts.none { it.isNotBlank() }) {
                        translatingTabId = null
                        webPool.runJsOnTab(tab.id, PageTranslator.CLEAR_JS)
                        return@evaluateJsForResult
                    }
                    _uiState.update { it.copy(statusMessage = appString(R.string.translate_in_progress)) }
                    val target = SupportedLanguages.translateTarget(st.settings.translateTargetLang)
                    viewModelScope.launch {
                        val translated = withContext(Dispatchers.IO) { PageTranslator.translateAll(res.texts, target) }
                        translatingTabId = null
                        if (translated == null) {
                            webPool.runJsOnTab(tab.id, PageTranslator.CLEAR_JS)
                            _uiState.update { it.copy(statusMessage = appString(R.string.translate_failed)) }
                        } else {
                            webPool.runJsOnTab(tab.id, PageTranslator.buildApplyJs(translated))
                            _uiState.update { it.copy(statusMessage = appString(R.string.translate_done)) }
                        }
                    }
                }
                else -> translatingTabId = null
            }
        }
    }

    // --- Wave 2: account-free export / import (on demand only) ---
    fun exportBookmarksHtmlText(): String = BackupPortability.exportBookmarksHtml(_uiState.value.bookmarks)

    fun exportBackupJsonText(): String =
        BackupPortability.exportBackupJson(_uiState.value.bookmarks, _uiState.value.settings)

    /** Returns a localized result message for the caller to show. */
    fun importBackupBytes(bytes: ByteArray?, applySettings: Boolean = true): String {
        return when (val res = BackupPortability.importBytes(bytes)) {
            is BackupImportResult.Failure -> appString(
                when (res.reason) {
                    BackupImportResult.Reason.TOO_LARGE -> R.string.backup_import_too_large
                    else -> R.string.backup_import_invalid
                }
            )
            is BackupImportResult.Success -> {
                val (merged, added) = BackupPortability.mergeBookmarks(_uiState.value.bookmarks, res.bookmarks)
                _uiState.update { it.copy(bookmarks = merged) }
                val newSettings = res.settings
                if (applySettings && newSettings != null) {
                    updateSettings(newSettings, quiet = true)
                } else {
                    persist()
                }
                appString(R.string.backup_import_done, added, res.rejected)
            }
        }
    }

    // --- Wave 2: per-site controls (only while perSiteControlsEnabled) ---
    fun activeSiteHost(): String = SiteControls.hostOf(_uiState.value.activeTab?.url)

    private fun updateSiteRules(transform: (SiteControlRules) -> SiteControlRules, reloadActive: Boolean) {
        val st = _uiState.value
        if (!st.settings.perSiteControlsEnabled) return
        val next = transform(siteControlRules())
        val activeHost = SiteControls.hostOf(st.activeTab?.url)
        val nextActiveZoom = if (activeHost.isNotEmpty()) SiteControls.zoomForHost(activeHost, next) else st.activeSiteZoom
        _uiState.update {
            it.copy(
                settings = it.settings.copy(siteZoomLevels = next.siteZoomLevels),
                jsDisabledDomains = next.jsDisabledDomains,
                autoplayBlockedDomains = next.autoplayBlockedDomains,
                autoplayAllowedDomains = next.autoplayAllowedDomains,
                notificationsAllowedDomains = next.notificationsAllowedDomains,
                notificationsBlockedDomains = next.notificationsBlockedDomains,
                activeSiteZoom = nextActiveZoom
            )
        }
        persist()
        webPool.reapplySiteControls(reloadAll = false)
        if (reloadActive) st.activeTab?.let { webPool.reload(it.id) }
    }

    fun setSiteZoomControl(host: String, zoomPercent: Int) =
        updateSiteRules({ SiteControls.withZoom(it, host, zoomPercent) }, reloadActive = false)

    fun setSiteJavascript(host: String, choice: SiteChoice) =
        updateSiteRules({ SiteControls.withJs(it, host, choice) }, reloadActive = true)

    fun setSiteAutoplay(host: String, choice: SiteChoice) =
        updateSiteRules({ SiteControls.withAutoplay(it, host, choice) }, reloadActive = true)

    fun setSiteNotifications(host: String, choice: SiteChoice) =
        updateSiteRules({ SiteControls.withNotifications(it, host, choice) }, reloadActive = true)

    fun resetSiteControls(host: String) =
        updateSiteRules({ SiteControls.resetHost(it, host) }, reloadActive = true)

    // --- Wave 3: Cookie-aware media saver & Reader Mode polish ---
    fun scanActiveTabMedia() {
        val st = _uiState.value
        if (!st.settings.mediaSaverEnabled) return
        val tab = st.activeTab ?: return
        if (!MediaSaver.isDownloadableMediaUrl(tab.url)) {
            _uiState.update { it.copy(detectedMedia = emptyList(), scanningMedia = false) }
            return
        }
        _uiState.update { it.copy(scanningMedia = true) }
        webPool.evaluateJsForResult(tab.id, MediaSaver.COLLECT_MEDIA_JS) { raw ->
            val items = MediaSaver.parseMediaList(raw)
            _uiState.update { it.copy(detectedMedia = items, scanningMedia = false) }
        }
    }

    fun saveMediaItem(item: MediaItem) {
        val st = _uiState.value
        if (!st.settings.mediaSaverEnabled) return
        val tab = st.activeTab
        val ua = tab?.let { webPool.getUserAgent(it.id) }
        val result = MediaSaver.enqueueDownload(getApplication(), item, tab?.url, ua)
        if (result == null) {
            _uiState.update { it.copy(statusMessage = appString(R.string.media_save_failed)) }
        } else {
            val (dlId, filename) = result
            val entry = DownloadEntry(downloadManagerId = dlId, filename = filename, url = item.url, ephemeral = tab?.incognito == true)
            _uiState.update { cur ->
                cur.copy(
                    downloads = (listOf(entry) + cur.downloads).take(DownloadHistory.MAX),
                    statusMessage = appString(R.string.media_save_started, filename)
                )
            }
            persist()
        }
    }

    fun setReaderTheme(theme: String) {
        val safe = ReaderMode.sanitizeTheme(theme)
        updateSettings(_uiState.value.settings.copy(readerTheme = safe))
    }

    fun setReaderFontSize(sizeSp: Int) {
        val safe = ReaderMode.sanitizeFontSize(sizeSp)
        updateSettings(_uiState.value.settings.copy(readerFontSizeSp = safe))
    }

    // --- Wave 3: Multiple browser profiles (isolated storage namespaces) ---
    fun createProfile(name: String) {
        if (!_uiState.value.settings.multiProfilesEnabled) return
        val created = profileManager.createProfile(name)
        _uiState.update {
            it.copy(
                profiles = profileManager.list(),
                statusMessage = appString(R.string.profile_created, created.name)
            )
        }
    }

    fun switchProfile(profileId: String) {
        if (!_uiState.value.settings.multiProfilesEnabled) return
        if (profileId == _uiState.value.activeProfileId) return
        persist()
        val targetId = profileManager.setActiveProfile(profileId)
        store = BrowserStore(getApplication<Application>(), targetId)
        val loaded = store.load()
        val keptSettings = loaded.settings.copy(multiProfilesEnabled = true)
        adBlock.replaceDisabledDomains(loaded.adblockDisabledDomains)
        _uiState.update { cur ->
            cur.copy(
                settings = keptSettings,
                bookmarks = loaded.bookmarks,
                history = loaded.history,
                downloads = loaded.downloads,
                speedDial = loaded.speedDial,
                forceDarkDomains = loaded.forceDarkDomains,
                webrtcAllowedDomains = loaded.webrtcAllowedDomains,
                siteZoom = loaded.siteZoom,
                jsDisabledDomains = loaded.jsDisabledDomains,
                autoplayBlockedDomains = loaded.autoplayBlockedDomains,
                autoplayAllowedDomains = loaded.autoplayAllowedDomains,
                notificationsAllowedDomains = loaded.notificationsAllowedDomains,
                notificationsBlockedDomains = loaded.notificationsBlockedDomains,
                profiles = profileManager.list(),
                activeProfileId = targetId,
                statusMessage = appString(
                    R.string.profile_switched,
                    profileManager.list().find { it.id == targetId }?.name ?: ProfileManager.DEFAULT_NAME
                )
            )
        }
    }

    fun renameProfile(profileId: String, newName: String) {
        if (!_uiState.value.settings.multiProfilesEnabled) return
        val updated = profileManager.renameProfile(profileId, newName)
        _uiState.update { it.copy(profiles = updated) }
    }

    fun deleteProfile(profileId: String) {
        if (!_uiState.value.settings.multiProfilesEnabled || profileId == ProfileManager.DEFAULT_ID) return
        val wasActive = profileId == _uiState.value.activeProfileId
        val (nextActive, updated) = profileManager.deleteProfile(profileId)
        if (wasActive) {
            store = BrowserStore(getApplication<Application>(), nextActive)
            val loaded = store.load()
            adBlock.replaceDisabledDomains(loaded.adblockDisabledDomains)
            _uiState.update { cur ->
                cur.copy(
                    settings = loaded.settings.copy(multiProfilesEnabled = true),
                    bookmarks = loaded.bookmarks,
                    history = loaded.history,
                    downloads = loaded.downloads,
                    speedDial = loaded.speedDial,
                    forceDarkDomains = loaded.forceDarkDomains,
                    webrtcAllowedDomains = loaded.webrtcAllowedDomains,
                    siteZoom = loaded.siteZoom,
                    jsDisabledDomains = loaded.jsDisabledDomains,
                    autoplayBlockedDomains = loaded.autoplayBlockedDomains,
                    autoplayAllowedDomains = loaded.autoplayAllowedDomains,
                    notificationsAllowedDomains = loaded.notificationsAllowedDomains,
                    notificationsBlockedDomains = loaded.notificationsBlockedDomains,
                    profiles = updated,
                    activeProfileId = nextActive,
                    statusMessage = appString(R.string.profile_deleted)
                )
            }
        } else {
            _uiState.update { it.copy(profiles = updated, statusMessage = appString(R.string.profile_deleted)) }
        }
    }

    // --- Wave 3: Lightweight mobile DevTools ---
    fun refreshDevTools() {
        val st = _uiState.value
        if (!st.settings.mobileDevToolsEnabled) return
        val tab = st.activeTab ?: return
        _uiState.update {
            it.copy(
                devToolsConsole = devToolsStore.consoleLogs(tab.id),
                devToolsNetwork = devToolsStore.networkLogs(tab.id)
            )
        }
        webPool.evaluateJsForResult(tab.id, MobileDevToolsStore.COLLECT_PAGE_INFO_JS) { raw ->
            _uiState.update { it.copy(devToolsPageInfo = MobileDevToolsStore.parsePageInfo(raw)) }
        }
    }

    fun clearDevToolsLogs() {
        val tabId = _uiState.value.activeTab?.id
        if (tabId != null) devToolsStore.clearTab(tabId) else devToolsStore.clearAll()
        _uiState.update { it.copy(devToolsConsole = emptyList(), devToolsNetwork = emptyList()) }
    }

    fun clearActiveTabLocalStorage() {
        val st = _uiState.value
        if (!st.settings.mobileDevToolsEnabled) return
        val tab = st.activeTab ?: return
        webPool.evaluateJsForResult(tab.id, MobileDevToolsStore.CLEAR_LOCAL_STORAGE_JS) {
            refreshDevTools()
            _uiState.update { it.copy(statusMessage = appString(R.string.devtools_storage_cleared)) }
        }
    }

    private var persistSoonJob: Job? = null

    private fun persistSoon() {
        persistSoonJob?.cancel()
        persistSoonJob = viewModelScope.launch {
            delay(1200)
            persist()
        }
    }

    private val persistLock = Any()
    private var persistGeneration = 0

    private fun persist() {
        persistSoonJob?.cancel()
        persistSoonJob = null
        val token: Int
        val saved: PersistedBrowserState
        synchronized(persistLock) {
            persistGeneration += 1
            token = persistGeneration
            saved = persistedSnapshot()
        }
        viewModelScope.launch(Dispatchers.IO) {
            synchronized(persistLock) {
                if (token == persistGeneration) store.save(saved)
            }
        }
    }

    private fun persistBlocking() {
        persistSoonJob?.cancel()
        persistSoonJob = null
        synchronized(persistLock) {
            persistGeneration += 1
            store.save(persistedSnapshot())
        }
    }

    private fun persistedSnapshot(): PersistedBrowserState {
        val st = _uiState.value
        val normalTabs = st.tabs.filterNot { it.incognito }
        val activeIdx = normalTabs.indexOfFirst { it.id == st.activeTabId }.coerceAtLeast(0)
        return PersistedBrowserState(
                settings = st.settings,
                bookmarks = st.bookmarks,
                history = st.history,
                adblockDisabledDomains = adBlock.disabledDomainsSnapshot(),
                forceDarkDomains = st.forceDarkDomains,
                webrtcAllowedDomains = st.webrtcAllowedDomains,
                siteZoom = st.siteZoom,
                speedDial = st.speedDial,
                savedTabs = normalTabs.map { SavedTab(it.url, it.title, it.pinned, it.groupId, (it.groupName as String?) ?: "") },
                activeTabIndex = activeIdx,
                downloads = DownloadHistory.forPersist(st.downloads),
                jsDisabledDomains = st.jsDisabledDomains,
                autoplayBlockedDomains = st.autoplayBlockedDomains,
                autoplayAllowedDomains = st.autoplayAllowedDomains,
                notificationsAllowedDomains = st.notificationsAllowedDomains,
                notificationsBlockedDomains = st.notificationsBlockedDomains
            )
    }

    override fun onCleared() {
        super.onCleared()
        lanSyncManager.stopHost()
        stopDownloadObserver()
        persistBlocking()
        markCleanExit()
        vault.lock()
        webPool.destroyAll()
    }
}
