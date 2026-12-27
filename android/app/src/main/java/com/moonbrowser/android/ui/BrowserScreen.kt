package com.moonbrowser.android.ui
import androidx.compose.ui.res.stringResource
import com.moonbrowser.android.R
import com.moonbrowser.android.web.OmniboxSuggest

import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.ActivityInfo
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.view.SoundEffectConstants
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.activity.compose.BackHandler
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import com.moonbrowser.android.storage.UpdateChecker
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import com.moonbrowser.android.adblock.AdBlockEngine
import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.model.SupportedLanguages
import com.moonbrowser.android.model.VaultEntry
import com.moonbrowser.android.privacy.PrivacyUtils
import com.moonbrowser.android.web.SiteControls
import com.moonbrowser.android.ui.theme.*
import com.moonbrowser.android.vault.VaultManager
import com.moonbrowser.android.viewmodel.BrowserUiState
import com.moonbrowser.android.viewmodel.BrowserViewModel
import kotlinx.coroutines.delay
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

enum class ActiveSheet {
    NONE, SHIELDS, SITE_CONTROLS, COMMANDS, TABS, BOOKMARKS, HISTORY, DOWNLOADS, VAULT, QR, LOCAL_SYNC, SETTINGS, MEDIA_SAVER, DEVTOOLS
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BrowserScreen(
    vm: BrowserViewModel,
    biometricAvailable: Boolean,
    onRequestBiometricUnlock: () -> Unit,
    onRequestEnableBiometric: () -> Unit,
    onExportVaultFile: (String) -> Unit,
    onImportVaultFile: (String) -> Unit,
    onPrintPage: () -> Unit,
    onEnterPip: () -> Unit,
    onOpenPrivateDnsSettings: () -> Unit,
    onImportBookmarksFile: () -> Unit,
    onImportPasswordsCsvFile: () -> Unit,
    onRequestDefaultBrowser: () -> Unit,
    onScanSyncQr: () -> Unit,
    onSecureScreenChanged: (Boolean) -> Unit = {},
    onExportBookmarksHtml: () -> Unit = {},
    onExportBackupJson: () -> Unit = {},
    onImportBackupFile: () -> Unit = {}
) {
    val state by vm.uiState.collectAsState()
    val fullscreenView by vm.fullscreenCustomView.collectAsState()
    val context = LocalContext.current
    val view = LocalView.current
    val focusManager = LocalFocusManager.current
    val omniboxFocus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    // New tab -> focus the address bar and open the keyboard (again shortly after, in case the
    // tab's WebView grabs focus while it is being attached).
    LaunchedEffect(state.addressFocusNonce) {
        if (state.addressFocusNonce > 0) {
            for (wait in longArrayOf(60L, 250L)) {
                delay(wait)
                try {
                    omniboxFocus.requestFocus()
                    keyboard?.show()
                } catch (_: IllegalStateException) {
                }
            }
        }
    }
    val snackbarHostState = remember { SnackbarHostState() }
    val cs = MaterialTheme.colorScheme

    var activeSheet by remember { mutableStateOf(ActiveSheet.NONE) }
    var omniboxText by remember { mutableStateOf("") }
    var omniboxFocused by remember { mutableStateOf(false) }
    var findBarOpen by remember { mutableStateOf(false) }
    var findQuery by remember { mutableStateOf("") }

    BackHandler(enabled = fullscreenView == null) {
        when {
            state.httpsWarning != null -> vm.dismissHttpsWarning()
            state.safeGuardWarning != null -> vm.dismissSafeGuardWarning()
            findBarOpen -> {
                findBarOpen = false
                findQuery = ""
                vm.clearFind()
            }
            activeSheet != ActiveSheet.NONE -> activeSheet = ActiveSheet.NONE
            state.activeTab?.canGoBack == true -> vm.goBack()
            else -> (context as? Activity)?.moveTaskToBack(true)
        }
    }
    var defaultBannerHiddenSession by remember { mutableStateOf(false) }

    LaunchedEffect(state.pendingSyncCode) {
        if (!state.pendingSyncCode.isNullOrBlank()) {
            activeSheet = ActiveSheet.LOCAL_SYNC
        }
    }

    val activeTab = state.activeTab
    val shouldSecureScreen = (activeTab?.isGhost == true) || (activeSheet == ActiveSheet.VAULT)
    LaunchedEffect(shouldSecureScreen) {
        onSecureScreenChanged(shouldSecureScreen)
    }

    val omniboxHits = remember(omniboxText, omniboxFocused, state.tabs, state.bookmarks, state.history, activeTab?.url, activeTab?.isGhost, activeTab?.incognito) {
        if (!omniboxFocused || omniboxText.isBlank() || omniboxText == activeTab?.url) emptyList()
        else OmniboxSuggest.rank(
            query = omniboxText,
            tabs = state.tabs.map { Triple(it.id, it.title, it.url) },
            bookmarks = state.bookmarks.map { it.title to it.url },
            history = state.history.map { it.title to it.url },
            includeHistory = activeTab?.isGhost != true && activeTab?.incognito != true
        )
    }

    fun playUiClickIfEnabled() {
        if (state.settings.uiSoundsEnabled) {
            try {
                view.playSoundEffect(SoundEffectConstants.CLICK)
            } catch (_: Exception) {
                val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
                am?.playSoundEffect(AudioManager.FX_KEY_CLICK, 0.25f)
            }
        }
    }

    fun copyToClipboard(label: String, text: String) {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText(label, text))
    }

    LaunchedEffect(activeTab?.id, activeTab?.url) {
        if (!omniboxFocused) {
            omniboxText = if (activeTab?.url == "moon://newtab") "" else (activeTab?.url ?: "")
        }
    }

    LaunchedEffect(state.statusMessage) {
        state.statusMessage?.let { msg ->
            snackbarHostState.showSnackbar(msg, duration = SnackbarDuration.Short)
            vm.consumeStatusMessage()
        }
    }

    val bottomToolbarOn = state.settings.bottomToolbarEnabled
    val addressRow: @Composable () -> Unit = {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(54.dp)
                        .padding(horizontal = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .height(38.dp)
                            .clip(RoundedCornerShape(20.dp))
                            .background(if (activeTab?.incognito == true) MoonIncognito.copy(alpha = 0.18f) else cs.background)
                            .border(
                                1.dp,
                                if (activeTab?.incognito == true) MoonIncognito else cs.outline,
                                RoundedCornerShape(20.dp)
                            )
                            .padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        val icon = when {
                            activeTab?.incognito == true -> Icons.Default.VisibilityOff
                            (activeTab?.url ?: "").startsWith("https://") -> Icons.Default.Lock
                            activeTab?.url == "moon://newtab" -> Icons.Default.DarkMode
                            else -> Icons.Default.Warning
                        }
                        val tint = when {
                            activeTab?.incognito == true -> MoonIncognito
                            (activeTab?.url ?: "").startsWith("https://") -> MoonOk
                            activeTab?.url == "moon://newtab" -> cs.primary
                            else -> MoonWarn
                        }
                        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(8.dp))
                        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                            if (omniboxText.isEmpty()) {
                                Text("Search or enter URL...", color = MoonMuted, fontSize = 14.sp)
                            }
                            BasicTextField(
                                value = omniboxText,
                                onValueChange = {
                                    omniboxFocused = true
                                    omniboxText = it
                                },
                                singleLine = true,
                                textStyle = TextStyle(color = cs.onSurface, fontSize = 14.sp),
                                cursorBrush = SolidColor(cs.primary),
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                                keyboardActions = KeyboardActions(onGo = {
                                    omniboxFocused = false
                                    focusManager.clearFocus()
                                    playUiClickIfEnabled()
                                    vm.navigate(omniboxText)
                                }),
                                modifier = Modifier.fillMaxWidth().focusRequester(omniboxFocus)
                            )
                        }
                    }

                    // Shields Pill -> Opens Shields breakdown sheet
                    Row(
                        modifier = Modifier
                            .height(34.dp)
                            .clip(RoundedCornerShape(17.dp))
                            .background(cs.surfaceVariant)
                            .border(
                                1.dp,
                                if (state.activeSiteAdblockEnabled) MoonOk.copy(alpha = 0.5f) else cs.outline,
                                RoundedCornerShape(17.dp)
                            )
                            .clickable {
                                playUiClickIfEnabled()
                                activeSheet = if (state.settings.perSiteControlsEnabled) ActiveSheet.SITE_CONTROLS else ActiveSheet.SHIELDS
                            }
                            .padding(horizontal = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(3.dp)
                    ) {
                        Icon(
                            Icons.Default.Shield,
                            contentDescription = "Moon Shield",
                            tint = if (state.activeSiteAdblockEnabled) MoonOk else MoonMuted,
                            modifier = Modifier.size(15.dp)
                        )
                        Text(
                            text = "${activeTab?.blockedCount ?: 0}",
                            color = if (state.activeSiteAdblockEnabled) MoonOk else MoonMuted,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                    }

                    // Zoom-Aware Pill (only visible when page zoom != 100%; tap resets to 100%)
                    if (state.activeSiteZoom != 100) {
                        Box(
                            modifier = Modifier
                                .height(34.dp)
                                .clip(RoundedCornerShape(9.dp))
                                .background(cs.primary.copy(alpha = 0.2f))
                                .border(1.dp, cs.primary, RoundedCornerShape(9.dp))
                                .semantics {
                                    contentDescription = "Page zoom ${state.activeSiteZoom} percent, tap to reset to 100 percent"
                                    role = Role.Button
                                }
                                .clickable {
                                    playUiClickIfEnabled()
                                    vm.setSiteZoom(100)
                                }
                                .padding(horizontal = 7.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = "${state.activeSiteZoom}%",
                                color = cs.onSurface,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold
                            )
                        }
                    }

                    // Tabs Count Button
                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .clip(RoundedCornerShape(9.dp))
                            .background(cs.surfaceVariant)
                            .border(1.dp, cs.outline, RoundedCornerShape(9.dp))
                            .semantics {
                                contentDescription = "Tabs, ${state.tabs.size} open"
                                role = Role.Button
                            }
                            .clickable {
                                playUiClickIfEnabled()
                                activeSheet = ActiveSheet.TABS
                            },
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "${state.tabs.size}",
                            color = cs.onSurface,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Bold
                        )
                    }
                }
    }

    val omniboxSuggestList: @Composable () -> Unit = {
        if (omniboxHits.isNotEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(cs.surface)
                    .padding(horizontal = 10.dp, vertical = 4.dp)
            ) {
                omniboxHits.forEach { hit ->
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .clickable {
                                playUiClickIfEnabled()
                                omniboxFocused = false
                                focusManager.clearFocus()
                                keyboard?.hide()
                                if (hit.kind == "tab" && hit.tabId != null) vm.switchTab(hit.tabId)
                                else vm.navigate(hit.url)
                            }
                            .padding(horizontal = 8.dp, vertical = 6.dp)
                    ) {
                        Text(hit.title, color = cs.onSurface, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text("${hit.kind} · ${hit.url}", color = MoonMuted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }

    Scaffold(
        containerColor = cs.background,
        snackbarHost = { SnackbarHost(snackbarHostState) },
        topBar = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(cs.surface)
                    .statusBarsPadding()
            ) {
                if (!bottomToolbarOn) {
                    addressRow()
                    omniboxSuggestList()
                }

                // Find in Page Bar
                if (!state.showOnboarding && !state.isDefaultBrowser && !state.settings.defaultBrowserPromptDismissed && !defaultBannerHiddenSession && activeTab?.isGhost != true) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(cs.primary.copy(alpha = 0.14f))
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            "Make MoonBrowser your default browser?",
                            fontSize = 12.sp,
                            color = cs.onSurface,
                            modifier = Modifier.weight(1f)
                        )
                        TextButton(
                            onClick = { defaultBannerHiddenSession = true; onRequestDefaultBrowser() },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp)
                        ) { Text("Set", fontSize = 12.sp, fontWeight = FontWeight.Bold) }
                        TextButton(
                            onClick = { defaultBannerHiddenSession = true; vm.dismissDefaultBrowserPrompt() },
                            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp)
                        ) { Text("Never", fontSize = 11.sp, color = MoonMuted) }
                    }
                }

                // Update prompt: Update now / Skip this version / Ask again next time
                val upd = state.updateCheckResult
                if (!state.showOnboarding && upd?.status == "update_available") {
                    UpdateDialog(
                        res = upd,
                        progress = state.updateProgress,
                        error = state.updateError,
                        onUpdateNow = { vm.startUpdateDownload() },
                        onSkip = { vm.skipUpdateVersion() },
                        onLater = { vm.dismissUpdateBanner() },
                        onCancel = { vm.cancelUpdateDownload() },
                        onOpenPage = { vm.dismissUpdateBanner(); vm.createTab(url = UpdateChecker.RELEASES_PAGE, incognito = false) }
                    )
                }

                // Android Ghost Tab Privacy Status Banner (parity with Desktop Ghost Windows)
                if (activeTab?.isGhost == true && state.ghostProxyReady) {
                    var ghostStatusExpanded by remember { mutableStateOf(false) }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(Color(0xFF231540))
                            .clickable { ghostStatusExpanded = !ghostStatusExpanded }
                            .padding(horizontal = 10.dp, vertical = 5.dp)
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Text(
                                stringResource(R.string.ghost_active_status),
                                color = Color(0xFFE0C8FF),
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f)
                            )
                            Text(
                                if (ghostStatusExpanded) "▲" else "▼",
                                color = Color(0xFFC5A3FF),
                                fontSize = 10.sp
                            )
                        }
                        if (ghostStatusExpanded) {
                            Spacer(Modifier.height(4.dp))
                            Text(
                                stringResource(R.string.ghost_proxy_line, state.ghostProxyStatus),
                                color = Color(0xFFD4C2F0),
                                fontSize = 11.sp
                            )
                            Text(
                                stringResource(R.string.ghost_privacy_line),
                                color = Color(0xFFD4C2F0),
                                fontSize = 11.sp
                            )
                            Spacer(Modifier.height(4.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                FilledTonalButton(
                                    onClick = {
                                        ghostStatusExpanded = false
                                        vm.navigate("https://check.torproject.org/")
                                    },
                                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 2.dp)
                                ) {
                                    Text(stringResource(R.string.ghost_check_leaks), fontSize = 11.sp)
                                }
                                TextButton(
                                    onClick = { ghostStatusExpanded = false },
                                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)
                                ) {
                                    Text(stringResource(R.string.ghost_hide), fontSize = 11.sp, color = Color(0xFFC5A3FF))
                                }
                            }
                        }
                    }
                }

                // Local Crash Recovery Banner (zero telemetry)
                val crashRec = state.crashRecovery
                if (!state.showOnboarding && crashRec != null) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(MoonWarn.copy(alpha = 0.14f))
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            "Closed unexpectedly — ${crashRec.tabCount} tab(s) saved locally",
                            fontSize = 12.sp,
                            color = cs.onSurface,
                            modifier = Modifier.weight(1f)
                        )
                        TextButton(
                            onClick = { vm.restoreCrashedSession() },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp)
                        ) { Text("Restore", fontSize = 12.sp, color = MoonWarn, fontWeight = FontWeight.Bold) }
                        TextButton(
                            onClick = { vm.dismissCrashRecovery() },
                            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp)
                        ) { Text("Fresh", fontSize = 11.sp, color = MoonMuted) }
                    }
                }
                if (findBarOpen) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(cs.surfaceVariant)
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        LaunchedEffect(findQuery, findBarOpen) {
                            if (!findBarOpen) return@LaunchedEffect
                            kotlinx.coroutines.delay(140)
                            vm.findInPage(findQuery)
                        }
                        OutlinedTextField(
                            value = findQuery,
                            onValueChange = { findQuery = it },
                            placeholder = { Text("Find in page...", fontSize = 13.sp) },
                            singleLine = true,
                            modifier = Modifier.weight(1f)
                        )
                        Text(
                            "${if (state.findMatchCount > 0) state.findActiveOrdinal + 1 else 0}/${state.findMatchCount}",
                            color = MoonMuted,
                            fontSize = 12.sp
                        )
                        IconButton(onClick = { vm.findNext(false) }) {
                            Icon(Icons.Default.KeyboardArrowUp, contentDescription = "Prev")
                        }
                        IconButton(onClick = { vm.findNext(true) }) {
                            Icon(Icons.Default.KeyboardArrowDown, contentDescription = "Next")
                        }
                        IconButton(onClick = {
                            findBarOpen = false
                            findQuery = ""
                            vm.clearFind()
                        }) {
                            Icon(Icons.Default.Close, contentDescription = "Close")
                        }
                    }
                }

                if (activeTab?.loading == true && activeTab.progress in 1..99) {
                    LinearProgressIndicator(
                        progress = { activeTab.progress / 100f },
                        modifier = Modifier.fillMaxWidth().height(2.dp),
                        color = cs.primary,
                        trackColor = cs.background
                    )
                }

                state.pendingSavePassword?.let { pending ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(cs.surfaceVariant)
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = "Save login for ${pending.domain}?",
                            color = cs.onSurface,
                            fontSize = 13.sp,
                            modifier = Modifier.weight(1f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        TextButton(onClick = {
                            if (state.vaultUnlocked) vm.savePendingPasswordIfReady()
                            else activeSheet = ActiveSheet.VAULT
                        }) { Text("Save", color = cs.primary) }
                        TextButton(onClick = { vm.dismissPendingPassword() }) { Text("Dismiss", color = MoonMuted) }
                    }
                }
                HorizontalDivider(color = cs.outline, thickness = 1.dp)
            }
        },
        bottomBar = {
            if (bottomToolbarOn) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(cs.surface)
                        .imePadding()
                        .navigationBarsPadding()
                ) {
                    HorizontalDivider(color = cs.outline, thickness = 1.dp)
                    omniboxSuggestList()
                    Spacer(Modifier.height(6.dp))
                    addressRow()
                    Spacer(Modifier.height(4.dp))
                    ConfigurableToolbarRow(
                        buttons = ToolbarConfig.sanitize(state.settings.toolbarButtons)
                            .filter { it != ToolbarConfig.TRANSLATE || state.settings.pageTranslateEnabled },
                        actions = ToolbarActions(
                            canGoBack = activeTab?.canGoBack == true,
                            canGoForward = activeTab?.canGoForward == true,
                            loading = activeTab?.loading == true,
                            tabCount = state.tabs.size,
                            forceDarkActive = state.activeSiteForceDark,
                            onBack = { vm.goBack() },
                            onForward = { vm.goForward() },
                            onReloadOrStop = { vm.reloadOrStop() },
                            onHome = { playUiClickIfEnabled(); vm.navigate(state.settings.homepage) },
                            onNewTab = { playUiClickIfEnabled(); vm.createTab(incognito = false) },
                            onTabs = { playUiClickIfEnabled(); activeSheet = ActiveSheet.TABS },
                            onShare = {
                                val shareUrl = activeTab?.url.orEmpty()
                                if (shareUrl.startsWith("http://") || shareUrl.startsWith("https://")) {
                                    try {
                                        val send = android.content.Intent(android.content.Intent.ACTION_SEND).apply {
                                            type = "text/plain"
                                            putExtra(android.content.Intent.EXTRA_TEXT, shareUrl)
                                        }
                                        context.startActivity(android.content.Intent.createChooser(send, null))
                                    } catch (_: Exception) {
                                    }
                                }
                            },
                            onBookmarks = { activeSheet = ActiveSheet.BOOKMARKS },
                            onFind = { findBarOpen = true },
                            onReader = { vm.toggleReaderMode() },
                            onForceDark = { vm.toggleSiteForceDark() },
                            onSettings = { activeSheet = ActiveSheet.SETTINGS },
                            onTranslate = { playUiClickIfEnabled(); vm.togglePageTranslation() }
                        )
                    )
                }
            } else {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(cs.surface)
                    .navigationBarsPadding()
            ) {
                HorizontalDivider(color = cs.outline, thickness = 1.dp)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(48.dp)
                        .padding(horizontal = 2.dp),
                    horizontalArrangement = Arrangement.SpaceEvenly,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    IconButton(onClick = { vm.goBack() }, enabled = activeTab?.canGoBack == true) {
                        Icon(
                            Icons.Default.ArrowBack,
                            contentDescription = "Back",
                            tint = if (activeTab?.canGoBack == true) cs.onSurface else MoonMuted.copy(alpha = 0.4f)
                        )
                    }
                    IconButton(onClick = { vm.goForward() }, enabled = activeTab?.canGoForward == true) {
                        Icon(
                            Icons.Default.ArrowForward,
                            contentDescription = "Forward",
                            tint = if (activeTab?.canGoForward == true) cs.onSurface else MoonMuted.copy(alpha = 0.4f)
                        )
                    }
                    IconButton(onClick = { vm.reloadOrStop() }) {
                        Icon(
                            if (activeTab?.loading == true) Icons.Default.Close else Icons.Default.Refresh,
                            contentDescription = "Reload",
                            tint = cs.onSurface
                        )
                    }
                    // Quick Search / Commands Palette
                    IconButton(onClick = { playUiClickIfEnabled(); activeSheet = ActiveSheet.COMMANDS }) {
                        Icon(Icons.Default.Search, contentDescription = "Quick Search & Tools", tint = cs.primary)
                    }
                    val isBookmarked = activeTab != null && state.bookmarks.any { it.url == activeTab.url }
                    IconButton(onClick = { vm.toggleBookmarkCurrent() }) {
                        Icon(
                            if (isBookmarked) Icons.Default.Star else Icons.Default.StarBorder,
                            contentDescription = "Bookmark",
                            tint = if (isBookmarked) MoonWarn else cs.onSurface
                        )
                    }
                    IconButton(onClick = { activeSheet = ActiveSheet.VAULT }) {
                        Icon(Icons.Default.Key, contentDescription = "Vault", tint = cs.primary)
                    }
                    IconButton(onClick = { activeSheet = ActiveSheet.BOOKMARKS }) {
                        Icon(Icons.Default.Bookmarks, contentDescription = "Bookmarks", tint = cs.onSurface)
                    }
                    IconButton(onClick = { activeSheet = ActiveSheet.SETTINGS }) {
                        Icon(Icons.Default.Settings, contentDescription = "Settings", tint = cs.onSurface)
                    }
                }
            }
            }
        }
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .background(cs.background)
        ) {
            if (activeTab?.url == "moon://newtab") {
                NewTabPageView(
                    state = state,
                    onNavigate = { vm.navigate(it) },
                    onAddSpeedDial = { t, u -> vm.addSpeedDial(t, u) },
                    onRemoveSpeedDial = { vm.removeSpeedDial(it) }
                )
            } else if (activeTab?.isGhost == true && !state.ghostProxyReady) {
                // Ghost Tab fail-closed screen: refuses direct traffic until Tor/Orbot or SOCKS5 proxy is reachable
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color(0xFF120B24))
                        .padding(24.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Text(stringResource(R.string.ghost_fail_closed), color = Color(0xFFD9B8FF), fontWeight = FontWeight.Bold, fontSize = 16.sp)
                    Spacer(Modifier.height(10.dp))
                    Text(
                        state.ghostProxyStatus,
                        color = MoonMuted,
                        fontSize = 13.sp,
                        textAlign = TextAlign.Center
                    )
                    Spacer(Modifier.height(16.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(onClick = { vm.checkGhostProxyNow(tryDefaultOrbot = true) }) {
                            Text(stringResource(R.string.ghost_retry))
                        }
                        FilledTonalButton(onClick = { activeSheet = ActiveSheet.SETTINGS }) {
                            Text(stringResource(R.string.ghost_proxy_settings))
                        }
                    }
                }
            } else {
                val activeTabId = state.activeTabId
                val activeTabSleeping = state.activeTab?.sleeping == true
                DisposableEffect(Unit) {
                    onDispose { vm.detachActivityContext() }
                }
                AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { ctx ->
                        FrameLayout(ctx).apply {
                            layoutParams = ViewGroup.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT
                            )
                        }
                    },
                    update = { container ->
                        val targetTabId = activeTabId
                        @Suppress("UNUSED_VARIABLE")
                        val sleepingFlag = activeTabSleeping
                        val wv = if (targetTabId.isNotEmpty()) vm.getActiveWebView(container.context) else null
                        if (wv != null && (container.childCount != 1 || container.getChildAt(0) !== wv)) {
                            for (i in 0 until container.childCount) {
                                (container.getChildAt(i) as? android.webkit.WebView)?.onPause()
                            }
                            container.removeAllViews()
                            (wv.parent as? ViewGroup)?.removeView(wv)
                            container.addView(
                                wv,
                                FrameLayout.LayoutParams(
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                    ViewGroup.LayoutParams.MATCH_PARENT
                                )
                            )
                            wv.onResume()
                            wv.requestLayout()
                        }
                    }
                )
            }
        }
    }

    // HTTPS-Only Warning Dialog
    state.httpsWarning?.let { warn ->
        AlertDialog(
            onDismissRequest = { vm.dismissHttpsWarning() },
            containerColor = cs.surface,
            title = { Text("Connection Not Secure (HTTP)", color = MoonWarn) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("HTTPS-Only Mode blocked an unencrypted HTTP connection to:", fontSize = 13.sp)
                    Text(warn.url, color = MoonWarn, fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                }
            },
            confirmButton = { Button(onClick = { vm.upgradeHttpsWarning() }) { Text("Try HTTPS") } },
            dismissButton = {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    TextButton(onClick = { vm.proceedHttpWarning() }) { Text("Proceed HTTP", color = MoonWarn) }
                    TextButton(onClick = { vm.dismissHttpsWarning() }) { Text("Go Back", color = MoonMuted) }
                }
            }
        )
    }

    // Moon SafeGuard Warning Dialog (Phishing / Malware / Revoked Certificate)
    state.safeGuardWarning?.let { warn ->
        AlertDialog(
            onDismissRequest = { vm.dismissSafeGuardWarning() },
            containerColor = Color(0xFF210D14),
            title = { Text(warn.title, color = Color(0xFFFF4D6D), fontWeight = FontWeight.Bold) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(warn.detail, fontSize = 13.sp, color = cs.onSurface)
                    Text(warn.url, color = Color(0xFFFF8FA3), fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                    Text("Moon SafeGuard · ${warn.code}", fontSize = 11.sp, color = MoonMuted)
                }
            },
            confirmButton = {
                Button(onClick = { vm.dismissSafeGuardWarning() }) {
                    Text("Go Back to Safety")
                }
            },
            dismissButton = {
                TextButton(onClick = { vm.proceedSafeGuardWarning() }) {
                    Text("Proceed Anyway", color = Color(0xFFFF8FA3))
                }
            }
        )
    }

    // Tab Hang / Renderer Crash Prompt Dialog (Reload / Kill / Wait — zero telemetry)
    state.tabHangWarning?.let { hang ->
        val isHung = hang.kind == "hung"
        AlertDialog(
            onDismissRequest = { if (isHung) vm.dismissTabHangWarning() },
            containerColor = cs.surface,
            title = {
                Text(
                    if (isHung) "Tab Is Unresponsive" else "Tab Crashed",
                    color = MoonWarn,
                    fontWeight = FontWeight.Bold
                )
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        if (isHung) "This page stopped responding. Reload it cleanly, kill it to free CPU & RAM, or wait."
                        else "This tab's renderer exited unexpectedly. Your session is autosaved locally (no telemetry sent).",
                        fontSize = 13.sp,
                        color = cs.onSurface
                    )
                    if (hang.url.isNotBlank()) {
                        Text(hang.url, color = MoonWarn, fontFamily = FontFamily.Monospace, fontSize = 11.sp, maxLines = 2)
                    }
                }
            },
            confirmButton = {
                Button(onClick = { vm.reloadHungTab() }) { Text("Reload Tab") }
            },
            dismissButton = {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    TextButton(onClick = { vm.killHungTab() }) { Text("Kill Tab", color = MoonDanger) }
                    if (isHung) {
                        TextButton(onClick = { vm.dismissTabHangWarning() }) { Text("Wait", color = MoonMuted) }
                    }
                }
            }
        )
    }

    if (activeSheet != ActiveSheet.NONE) {
        ModalBottomSheet(
            onDismissRequest = { activeSheet = ActiveSheet.NONE },
            containerColor = cs.surface,
            contentColor = cs.onSurface
        ) {
            when (activeSheet) {
                ActiveSheet.SHIELDS -> ShieldsSheet(
                    state = state,
                    onToggleSite = { vm.toggleSiteAdblock() },
                    onToggleWebRtc = { vm.toggleSiteWebRtc() },
                    onToggleForceDark = { vm.toggleSiteForceDark() },
                    onZoomChange = { vm.setSiteZoom(it) },
                    onOpenSettings = { activeSheet = ActiveSheet.SETTINGS }
                )
                ActiveSheet.SITE_CONTROLS -> {
                    val host = vm.activeSiteHost()
                    val rules = vm.siteControlRules()
                    SiteControlsSheet(
                        host = host,
                        notifications = SiteControls.notificationsChoice(host, rules),
                        notificationsBlockedByDefault = state.settings.blockSiteNotificationsByDefault,
                        javascript = SiteControls.jsChoice(host, rules),
                        autoplay = SiteControls.autoplayChoice(host, rules),
                        autoplayBlockedGlobally = state.settings.blockAutoplaySound,
                        zoomPercent = SiteControls.zoomForHost(host, rules),
                        onNotifications = { vm.setSiteNotifications(host, it) },
                        onJavascript = { vm.setSiteJavascript(host, it) },
                        onAutoplay = { vm.setSiteAutoplay(host, it) },
                        onZoomChange = { vm.setSiteZoomControl(host, it) },
                        onReset = { vm.resetSiteControls(host) },
                        onOpenShields = { activeSheet = ActiveSheet.SHIELDS }
                    )
                }
                ActiveSheet.COMMANDS -> CommandPaletteSheet(
                    state = state,
                    onSwitchTab = { vm.switchTab(it); activeSheet = ActiveSheet.NONE },
                    onOpenUrl = { vm.navigate(it); activeSheet = ActiveSheet.NONE },
                    onFindInPage = { findBarOpen = true; activeSheet = ActiveSheet.NONE },
                    onReaderMode = { vm.toggleReaderMode(); activeSheet = ActiveSheet.NONE },
                    onTranslate = { if (state.settings.pageTranslateEnabled) vm.togglePageTranslation() else vm.translateCurrentPage(); activeSheet = ActiveSheet.NONE },
                    onQrCode = { activeSheet = ActiveSheet.QR },
                    onScreenshot = { full -> vm.captureScreenshot(full); activeSheet = ActiveSheet.NONE },
                    onPrint = { activeSheet = ActiveSheet.NONE; onPrintPage() },
                    onPip = { activeSheet = ActiveSheet.NONE; onEnterPip() },
                    onCopyCleanUrl = {
                        copyToClipboard("Clean URL", vm.getCleanActiveUrl())
                        activeSheet = ActiveSheet.NONE
                    },
                    onToggleMute = { activeTab?.let { vm.toggleMuteTab(it.id) }; activeSheet = ActiveSheet.NONE },
                    onOpenHistory = { activeSheet = ActiveSheet.HISTORY },
                    onOpenDownloads = { activeSheet = ActiveSheet.DOWNLOADS },
                    onOpenMediaSaver = { vm.scanActiveTabMedia(); activeSheet = ActiveSheet.MEDIA_SAVER },
                    onOpenDevTools = { vm.refreshDevTools(); activeSheet = ActiveSheet.DEVTOOLS }
                )
                ActiveSheet.TABS -> TabsSheet(
                    state = state,
                    memSummary = vm.getMemorySummaryMb(),
                    onSwitch = { vm.switchTab(it); activeSheet = ActiveSheet.NONE },
                    onClose = { vm.closeTab(it) },
                    onPin = { vm.togglePinTab(it) },
                    onMute = { vm.toggleMuteTab(it) },
                    onSetGroup = { id, grp -> vm.setTabGroup(id, grp) },
                    onNewTab = { vm.createTab(incognito = false); activeSheet = ActiveSheet.NONE },
                    onNewIncognito = { vm.createTab(incognito = true); activeSheet = ActiveSheet.NONE },
                    onNewGhost = { vm.createTab(incognito = true, isGhost = true); activeSheet = ActiveSheet.NONE },
                    onReopenClosed = { vm.reopenClosedTab(); activeSheet = ActiveSheet.NONE },
                    onReopenClosedAt = { idx -> vm.reopenClosedTabAt(idx); activeSheet = ActiveSheet.NONE },
                    onDuplicate = { vm.duplicateTab(it); activeSheet = ActiveSheet.NONE },
                    onSleepInactive = { vm.sleepInactiveTabsNow() },
                    organizer = TabOrganizerActions(
                        onSwitch = { vm.switchTab(it); activeSheet = ActiveSheet.NONE },
                        onClose = { vm.closeTab(it) },
                        onPin = { id, pin -> vm.setTabPinned(id, pin) },
                        onMute = { vm.toggleMuteTab(it) },
                        onMove = { id, d -> vm.moveTab(id, d) },
                        onAssignGroup = { id, g -> vm.assignTabGroup(id, g) },
                        onRenameGroup = { old, new -> vm.renameTabGroup(old, new) },
                        onUngroup = { vm.ungroupTabs(it) },
                        onCloseOthers = { vm.closeOtherTabs(it) },
                        onCloseRight = { vm.closeTabsToTheRight(it) }
                    )
                )
                ActiveSheet.BOOKMARKS -> BookmarksSheet(
                    state = state,
                    onOpen = { vm.navigate(it); activeSheet = ActiveSheet.NONE },
                    onOpenNewTab = { vm.createTab(url = it); activeSheet = ActiveSheet.NONE },
                    onDelete = { vm.deleteBookmark(it) },
                    onOpenHistory = { activeSheet = ActiveSheet.HISTORY },
                    onOpenDownloads = { activeSheet = ActiveSheet.DOWNLOADS }
                )
                ActiveSheet.HISTORY -> HistorySheet(
                    state = state,
                    onOpen = { vm.navigate(it); activeSheet = ActiveSheet.NONE },
                    onOpenNewTab = { vm.createTab(url = it); activeSheet = ActiveSheet.NONE },
                    onClear = { vm.clearHistory() }
                )
                ActiveSheet.DOWNLOADS -> DownloadsSheet(
                    state = state,
                    onCancel = { vm.cancelDownload(it) },
                    onRetry = { vm.retryDownload(it) },
                    onOpen = { vm.openDownload(it.id) },
                    onShowFolder = { vm.showDownloadsFolder() },
                    onCopyUrl = { vm.copyDownloadUrl(it) },
                    onRemove = { vm.removeDownload(it) },
                    onClearCompleted = { vm.clearCompletedDownloads() }
                )
                ActiveSheet.QR -> QrSheet(
                    cleanUrl = vm.getCleanActiveUrl().ifBlank { "https://www.google.com" },
                    onCopy = { copyToClipboard("Clean URL", it); activeSheet = ActiveSheet.NONE }
                )
                ActiveSheet.LOCAL_SYNC -> {
                    DisposableEffect(Unit) {
                        vm.startLanDiscoveryIfEnabled()
                        onDispose { vm.stopLanDiscovery() }
                    }
                    LocalSyncSheet(
                        state = state,
                        onScanQr = onScanSyncQr,
                        onOpenVault = { activeSheet = ActiveSheet.VAULT },
                        onSyncNow = { code, bm, pwd, tabs, rememberPeer ->
                            vm.performLocalWifiSync(code, bm, pwd, tabs, rememberPeer)
                        },
                        onToggleLanDiscovery = { vm.setLanDiscoveryEnabled(it) },
                        onResyncPeer = { peer, bm, pwd, tabs ->
                            vm.resyncWithDiscoveredPeer(peer, bm, pwd, tabs)
                        },
                        onForgetPeer = { vm.forgetPairedSyncPeer(it) }
                    )
                }
                ActiveSheet.VAULT -> VaultSheet(
                    state = state,
                    context = context,
                    biometricAvailable = biometricAvailable,
                    onCreateVault = { pw, err -> vm.createVault(pw, err) },
                    onUnlockVault = { pw, err -> vm.unlockVault(pw, err) },
                    onBiometricUnlock = onRequestBiometricUnlock,
                    onEnableBiometric = onRequestEnableBiometric,
                    onDisableBiometric = { vm.disableBiometric() },
                    onLock = { vm.lockVault() },
                    onUpsert = { id, origin, u, p, n, totp -> vm.upsertVaultEntry(id, origin, u, p, n, totp) },
                    onDelete = { vm.deleteVaultEntry(it) },
                    onAutofill = { vm.autofillEntry(it); activeSheet = ActiveSheet.NONE },
                    onCheckBreach = { vm.checkEntryBreach(it) },
                    onCheckAllBreaches = { vm.checkAllEntryBreaches() },
                    onImportCsv = onImportPasswordsCsvFile,
                    onTestPasskeys = { activeSheet = ActiveSheet.NONE; vm.createTab(url = "https://webauthn.io", incognito = false) },
                    onExport = onExportVaultFile,
                    onImport = onImportVaultFile
                )
                ActiveSheet.SETTINGS -> SettingsSheet(
                    state = state,
                    onSave = { vm.updateSettings(it) },
                    onRefreshLists = { vm.refreshAdblockListsNow() },
                    onCheckUpdates = { vm.checkForUpdatesNow() },
                    onOpenDownloads = { activeSheet = ActiveSheet.DOWNLOADS },
                    onOpenPrivateDns = onOpenPrivateDnsSettings,
                    onRequestDefaultBrowser = onRequestDefaultBrowser,
                    onImportBookmarks = { activeSheet = ActiveSheet.NONE; onImportBookmarksFile() },
                    onOpenWelcome = { activeSheet = ActiveSheet.NONE; vm.reopenOnboarding() },
                    onOpenLocalSync = { activeSheet = ActiveSheet.LOCAL_SYNC },
                    onSaveUserscript = { vm.saveUserscript(it) },
                    onEditUserscript = { id, src -> vm.editUserscript(id, src) },
                    onGetUserscriptSource = { vm.getUserscriptSource(it) },
                    onToggleUserscript = { id, en -> vm.toggleUserscript(id, en) },
                    onDeleteUserscript = { vm.deleteUserscript(it) },
                    onLiveSettings = { vm.updateSettingsQuietly(it) },
                    onExportBookmarksHtml = onExportBookmarksHtml,
                    onExportBackupJson = onExportBackupJson,
                    onImportBackup = onImportBackupFile,
                    onCreateProfile = { vm.createProfile(it) },
                    onSwitchProfile = { vm.switchProfile(it) },
                    onRenameProfile = { id, name -> vm.renameProfile(id, name) },
                    onDeleteProfile = { vm.deleteProfile(it) },
                    onInstallUserscriptFromUrl = { vm.installUserscriptFromUrl(it) },
                    onInstallPreset = { vm.installUserscriptPreset(it) },
                    onRemovePreset = { vm.removeUserscriptPreset(it) },
                    onToggleLanSyncHost = { en, pin -> vm.toggleLanSyncHost(en, pin) },
                    onLanSyncPull = { peer, pin -> vm.lanSyncPull(peer, pin) },
                    onLanSyncPush = { peer, pin -> vm.lanSyncPush(peer, pin) }
                )
                ActiveSheet.MEDIA_SAVER -> MediaSaverSheet(
                    items = state.detectedMedia,
                    scanning = state.scanningMedia,
                    onRescan = { vm.scanActiveTabMedia() },
                    onSave = { vm.saveMediaItem(it) }
                )
                ActiveSheet.DEVTOOLS -> MobileDevToolsSheet(
                    consoleLogs = state.devToolsConsole,
                    networkLogs = state.devToolsNetwork,
                    pageInfo = state.devToolsPageInfo,
                    onRefresh = { vm.refreshDevTools() },
                    onClearLogs = { vm.clearDevToolsLogs() },
                    onClearStorage = { vm.clearActiveTabLocalStorage() }
                )
                ActiveSheet.NONE -> {}
            }
            Spacer(Modifier.height(24.dp))
        }
    }

    if (state.showOnboarding) {
        OnboardingOverlay(
            state = state,
            onPreviewTheme = { preset, hex -> vm.previewTheme(preset, hex) },
            onImportBookmarks = onImportBookmarksFile,
            onImportPasswordsCsv = onImportPasswordsCsvFile,
            onCreateVault = { pw, err -> vm.createVault(pw, err) },
            onUnlockVault = { pw, err -> vm.unlockVault(pw, err) },
            onRequestDefaultBrowser = onRequestDefaultBrowser,
            onComplete = { preset, hex -> vm.completeOnboarding(preset, hex) }
        )
    }

    // Immersive full-screen HTML5 video overlay (hides system bars, allows landscape rotation, restores on exit)
    val fsCustomView = fullscreenView
    if (fsCustomView != null) {
        BackHandler(enabled = true) {
            vm.exitFullscreenCustomView()
        }
        DisposableEffect(fsCustomView) {
            val activity = context as? Activity
            val prevOrientation = activity?.requestedOrientation ?: ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            if (activity != null) {
                val window = activity.window
                WindowCompat.setDecorFitsSystemWindows(window, false)
                val controller = WindowInsetsControllerCompat(window, window.decorView)
                controller.systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                controller.hide(WindowInsetsCompat.Type.systemBars())
                activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR
            }
            onDispose {
                (fsCustomView.parent as? ViewGroup)?.removeView(fsCustomView)
                if (activity != null) {
                    val window = activity.window
                    val controller = WindowInsetsControllerCompat(window, window.decorView)
                    controller.show(WindowInsetsCompat.Type.systemBars())
                    WindowCompat.setDecorFitsSystemWindows(window, true)
                    activity.requestedOrientation = prevOrientation
                }
            }
        }
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black)
        ) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    FrameLayout(ctx).apply {
                        layoutParams = ViewGroup.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.MATCH_PARENT
                        )
                        (fsCustomView.parent as? ViewGroup)?.removeView(fsCustomView)
                        addView(
                            fsCustomView,
                            FrameLayout.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT
                            )
                        )
                    }
                },
                update = { container ->
                    if (container.childCount != 1 || container.getChildAt(0) !== fsCustomView) {
                        container.removeAllViews()
                        (fsCustomView.parent as? ViewGroup)?.removeView(fsCustomView)
                        container.addView(
                            fsCustomView,
                            FrameLayout.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT
                            )
                        )
                    }
                }
            )
        }
    }
}

@Composable
private fun OnboardingOverlay(
    state: BrowserUiState,
    onPreviewTheme: (String, String) -> Unit,
    onImportBookmarks: () -> Unit,
    onImportPasswordsCsv: () -> Unit,
    onCreateVault: (String, (String) -> Unit) -> Unit,
    onUnlockVault: (String, (String) -> Unit) -> Unit,
    onRequestDefaultBrowser: () -> Unit,
    onComplete: (String?, String?) -> Unit
) {
    val cs = MaterialTheme.colorScheme
    var step by remember { mutableStateOf(1) }
    var preset by remember { mutableStateOf(state.settings.themePreset) }
    var accent by remember { mutableStateOf(state.settings.accentHex) }
    var vaultPw by remember { mutableStateOf("") }
    var vaultErr by remember { mutableStateOf<String?>(null) }

    Surface(
        modifier = Modifier.fillMaxSize(),
        color = cs.background
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(22.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    (1..3).forEach { idx ->
                        Box(
                            modifier = Modifier
                                .width(28.dp)
                                .height(4.dp)
                                .clip(RoundedCornerShape(4.dp))
                                .background(if (idx <= step) cs.primary else cs.outline)
                        )
                    }
                }
                Text("Step $step of 3", color = MoonMuted, fontSize = 12.sp)
            }

            when (step) {
                1 -> {
                    Text("Welcome to MoonBrowser", fontSize = 24.sp, fontWeight = FontWeight.Bold, color = cs.onBackground)
                    Text(
                        "Ultra-light, dark, and private by default — built to stay fast and out of your way.",
                        fontSize = 14.sp,
                        color = MoonMuted
                    )
                    listOf(
                        "Featherweight" to "Low RAM usage, automatic tab sleeping, and zero background bloat.",
                        "Moon Shield & SafeGuard" to "Blocks ads, trackers, fingerprinting, phishing, and revoked certificates locally.",
                        "Local Encrypted Vault" to "AES-256-GCM + Argon2id password vault stored only on your device."
                    ).forEach { (t, desc) ->
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(cs.surface)
                                .border(1.dp, cs.outline, RoundedCornerShape(12.dp))
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Text(t, fontWeight = FontWeight.SemiBold, fontSize = 14.sp, color = cs.onSurface)
                            Text(desc, fontSize = 12.sp, color = MoonMuted)
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        TextButton(onClick = { onComplete(null, null) }) { Text("Skip", color = MoonMuted) }
                        Button(onClick = { step = 2 }) { Text("Get Started") }
                    }
                }
                2 -> {
                    Text("Import Bookmarks & Passwords", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = cs.onBackground)
                    Text(
                        "Import exported files from your previous browser 100% locally — nothing leaves your phone.",
                        fontSize = 13.sp,
                        color = MoonMuted
                    )
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(cs.surface)
                            .border(1.dp, cs.outline, RoundedCornerShape(12.dp))
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text("Bookmarks (.html / .json / .csv)", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                        Text("Currently saved: ${state.bookmarks.size} bookmark(s)", fontSize = 12.sp, color = MoonMuted)
                        Button(onClick = onImportBookmarks, modifier = Modifier.fillMaxWidth()) {
                            Text("Choose Bookmarks File")
                        }
                    }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(cs.surface)
                            .border(1.dp, cs.outline, RoundedCornerShape(12.dp))
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text("Saved Passwords (.csv)", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                        if (state.vaultUnlocked) {
                            Text("Local encrypted vault unlocked (${state.vaultEntries.size} logins).", fontSize = 12.sp, color = MoonOk)
                            Button(onClick = onImportPasswordsCsv, modifier = Modifier.fillMaxWidth()) {
                                Text("Choose Passwords CSV")
                            }
                        } else {
                            OutlinedTextField(
                                value = vaultPw,
                                onValueChange = { vaultPw = it; vaultErr = null },
                                label = { Text(if (state.vaultInitialized) "Master Password" else "Create Master Password (8+ chars)") },
                                visualTransformation = PasswordVisualTransformation(),
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth()
                            )
                            vaultErr?.let { Text(it, color = MoonDanger, fontSize = 12.sp) }
                            FilledTonalButton(
                                onClick = {
                                    if (state.vaultInitialized) {
                                        onUnlockVault(vaultPw) { vaultErr = it }
                                    } else {
                                        onCreateVault(vaultPw) { vaultErr = it }
                                    }
                                },
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Text(if (state.vaultInitialized) "Unlock Vault for CSV Import" else "Create Vault for CSV Import")
                            }
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        TextButton(onClick = { step = 1 }) { Text("Back", color = MoonMuted) }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = { step = 3 }) { Text("Skip", color = MoonMuted) }
                            Button(onClick = { step = 3 }) { Text("Next") }
                        }
                    }
                }
                else -> {
                    Text("Pick Your Accent & Default", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = cs.onBackground)
                    Text("Dark mode is always on. Pick an accent color and optionally set MoonBrowser as your default browser.", fontSize = 13.sp, color = MoonMuted)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf(
                            Triple("moon_purple", "Moon", "#7C8CFF"),
                            Triple("eclipse_red", "Eclipse Red", "#FA1E4E"),
                            Triple("nebula_teal", "Nebula Teal", "#00E5C0")
                        ).forEach { (id, label, hex) ->
                            FilterChip(
                                selected = preset == id,
                                onClick = { preset = id; accent = hex; onPreviewTheme(id, hex) },
                                label = { Text(label, fontSize = 12.sp) }
                            )
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        listOf("#7C8CFF", "#FA1E4E", "#00E5C0", "#F5B942", "#B56BFF", "#3AD29F").forEach { hex ->
                            Box(
                                modifier = Modifier
                                    .size(30.dp)
                                    .clip(CircleShape)
                                    .background(parseHexColor(hex))
                                    .border(if (accent.equals(hex, true)) 2.dp else 0.dp, Color.White, CircleShape)
                                    .clickable { accent = hex; onPreviewTheme(preset, hex) }
                            )
                        }
                    }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(cs.surface)
                            .border(1.dp, cs.outline, RoundedCornerShape(12.dp))
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text("Default Browser", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                        Text(
                            if (state.isDefaultBrowser) "MoonBrowser is already your default browser." else "Open links from other apps in MoonBrowser automatically.",
                            fontSize = 12.sp,
                            color = MoonMuted
                        )
                        FilledTonalButton(
                            onClick = onRequestDefaultBrowser,
                            enabled = !state.isDefaultBrowser,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text(if (state.isDefaultBrowser) "Default Browser ✓" else "Set as Default Browser")
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        TextButton(onClick = { step = 2 }) { Text("Back", color = MoonMuted) }
                        Button(onClick = { onComplete(preset, accent) }) { Text("Start Browsing") }
                    }
                }
            }
        }
    }
}

@Composable
private fun NewTabPageView(
    state: BrowserUiState,
    onNavigate: (String) -> Unit,
    onAddSpeedDial: (String, String) -> Unit,
    onRemoveSpeedDial: (String) -> Unit
) {
    val cs = MaterialTheme.colorScheme
    var search by remember { mutableStateOf("") }
    var showAdd by remember { mutableStateOf(false) }
    var addTitle by remember { mutableStateOf("") }
    var addUrl by remember { mutableStateOf("") }

    val nowTime = remember { SimpleDateFormat("HH:mm", Locale.getDefault()).format(Date()) }
    val nowDate = remember { SimpleDateFormat("EEEE, MMM d", Locale.getDefault()).format(Date()) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 20.dp, vertical = 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Text(nowTime, fontSize = 52.sp, fontWeight = FontWeight.Light, color = cs.onBackground)
        Text(nowDate, fontSize = 13.sp, color = MoonMuted)
        Spacer(Modifier.height(20.dp))
        OutlinedTextField(
            value = search,
            onValueChange = { search = it },
            placeholder = { Text("Search the web or enter URL...") },
            singleLine = true,
            shape = RoundedCornerShape(24.dp),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = {
                if (search.isNotBlank()) onNavigate(search)
            }),
            trailingIcon = {
                IconButton(onClick = { if (search.isNotBlank()) onNavigate(search) }) {
                    Icon(Icons.Default.ArrowForward, contentDescription = "Go", tint = cs.primary)
                }
            },
            modifier = Modifier.fillMaxWidth()
        )
        Spacer(Modifier.height(22.dp))
        LazyVerticalGrid(
            columns = GridCells.Fixed(3),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.weight(1f)
        ) {
            items(state.speedDial, key = { it.id }) { item ->
                Column(
                    modifier = Modifier
                        .clip(RoundedCornerShape(14.dp))
                        .background(cs.surface)
                        .border(1.dp, cs.outline, RoundedCornerShape(14.dp))
                        .clickable { onNavigate(item.url) }
                        .padding(12.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(cs.primary.copy(alpha = 0.16f)),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            item.title.firstOrNull()?.uppercase() ?: "M",
                            color = cs.primary,
                            fontWeight = FontWeight.Bold,
                            fontSize = 18.sp
                        )
                    }
                    Spacer(Modifier.height(6.dp))
                    Text(item.title, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        "Remove",
                        color = MoonMuted,
                        fontSize = 10.sp,
                        modifier = Modifier
                            .padding(top = 2.dp)
                            .clickable { onRemoveSpeedDial(item.id) }
                    )
                }
            }
            item {
                Column(
                    modifier = Modifier
                        .clip(RoundedCornerShape(14.dp))
                        .background(cs.surface)
                        .border(1.dp, cs.outline, RoundedCornerShape(14.dp))
                        .clickable { showAdd = !showAdd }
                        .padding(12.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(cs.primary.copy(alpha = 0.16f)),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(Icons.Default.Add, contentDescription = "Add", tint = cs.primary)
                    }
                    Spacer(Modifier.height(6.dp))
                    Text("Add Site", fontSize = 12.sp)
                }
            }
        }
        if (showAdd) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(cs.surface)
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                OutlinedTextField(value = addTitle, onValueChange = { addTitle = it }, label = { Text("Title") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(value = addUrl, onValueChange = { addUrl = it }, label = { Text("URL") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = {
                        if (addUrl.isNotBlank()) {
                            onAddSpeedDial(addTitle, addUrl)
                            addTitle = ""; addUrl = ""; showAdd = false
                        }
                    }) { Text("Save") }
                    TextButton(onClick = { showAdd = false }) { Text("Cancel") }
                }
            }
        }
    }
}

@Composable
private fun ShieldsSheet(
    state: BrowserUiState,
    onToggleSite: () -> Unit,
    onToggleWebRtc: () -> Unit,
    onToggleForceDark: () -> Unit,
    onZoomChange: (Int) -> Unit,
    onOpenSettings: () -> Unit
) {
    val cs = MaterialTheme.colorScheme
    val tab = state.activeTab
    val host = AdBlockEngine.extractHost(tab?.url ?: "").ifEmpty { "Current Page" }

    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column {
                Text("Moon Shield", fontWeight = FontWeight.Bold, fontSize = 18.sp)
                Text(host, color = MoonMuted, fontSize = 12.sp)
            }
            Switch(checked = state.activeSiteAdblockEnabled, onCheckedChange = { onToggleSite() })
        }

        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            StatTile("Ads", "${tab?.adsBlocked ?: 0}", Modifier.weight(1f))
            StatTile("Trackers", "${tab?.trackersBlocked ?: 0}", Modifier.weight(1f))
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            StatTile("Fingerprinting", "${tab?.fingerprintersBlocked ?: 0}", Modifier.weight(1f))
            StatTile("Cookie Banners", "${tab?.cookieBannersBlocked ?: 0}", Modifier.weight(1f))
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(cs.surfaceVariant)
                .padding(horizontal = 12.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text("Allow WebRTC (calls / meetings)", fontSize = 13.sp)
            Switch(checked = state.activeSiteWebRtcAllowed, onCheckedChange = { onToggleWebRtc() })
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(cs.surfaceVariant)
                .padding(horizontal = 12.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text("Force Dark Mode (this site)", fontSize = 13.sp)
            Switch(checked = state.activeSiteForceDark, onCheckedChange = { onToggleForceDark() })
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(cs.surfaceVariant)
                .padding(horizontal = 12.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text("Site Zoom: ${state.activeSiteZoom}%", fontSize = 13.sp)
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                FilledTonalButton(onClick = { onZoomChange(state.activeSiteZoom - 10) }, contentPadding = PaddingValues(horizontal = 10.dp)) { Text("-") }
                FilledTonalButton(onClick = { onZoomChange(100) }, contentPadding = PaddingValues(horizontal = 10.dp)) { Text("100%") }
                FilledTonalButton(onClick = { onZoomChange(state.activeSiteZoom + 10) }, contentPadding = PaddingValues(horizontal = 10.dp)) { Text("+") }
            }
        }

        Text(
            "Active: EasyPrivacy, uBlock Privacy, Peter Lowe, AdGuard Tracking, URLhaus, EasyList Cookie, Session+Site Farbling, WebRTC IP Guard, Sec-GPC, 3P Storage Blocked, AMP Redirect, Autoplay Blocked.",
            color = MoonMuted,
            fontSize = 11.sp
        )
        FilledTonalButton(onClick = onOpenSettings, modifier = Modifier.fillMaxWidth()) {
            Text("Privacy & Filter List Settings")
        }
    }
}

@Composable
private fun StatTile(label: String, value: String, modifier: Modifier = Modifier) {
    val cs = MaterialTheme.colorScheme
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(10.dp))
            .background(cs.surfaceVariant)
            .border(1.dp, cs.outline, RoundedCornerShape(10.dp))
            .padding(10.dp)
    ) {
        Text(value, fontSize = 20.sp, fontWeight = FontWeight.Bold, color = cs.primary)
        Text(label, fontSize = 11.sp, color = MoonMuted)
    }
}

@Composable
private fun CommandPaletteSheet(
    state: BrowserUiState,
    onSwitchTab: (String) -> Unit,
    onOpenUrl: (String) -> Unit,
    onFindInPage: () -> Unit,
    onReaderMode: () -> Unit,
    onTranslate: () -> Unit,
    onQrCode: () -> Unit,
    onScreenshot: (Boolean) -> Unit,
    onPrint: () -> Unit,
    onPip: () -> Unit,
    onCopyCleanUrl: () -> Unit,
    onToggleMute: () -> Unit,
    onOpenHistory: () -> Unit,
    onOpenDownloads: () -> Unit,
    onOpenMediaSaver: () -> Unit = {},
    onOpenDevTools: () -> Unit = {}
) {
    val cs = MaterialTheme.colorScheme
    var query by remember { mutableStateOf("") }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text("Quick Search & Page Tools", fontWeight = FontWeight.Bold, fontSize = 18.sp)
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text("Search tabs, bookmarks, history, or URL...") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth()
        )
        if (query.isNotBlank()) {
            val q = query.trim()
            val activeGhost = state.tabs.firstOrNull { it.id == state.activeTabId }?.let { it.isGhost || it.incognito } == true
            OmniboxSuggest.rank(
                query = q,
                tabs = state.tabs.map { Triple(it.id, it.title, it.url) },
                bookmarks = state.bookmarks.map { it.title to it.url },
                history = state.history.map { it.title to it.url },
                includeHistory = !activeGhost,
                limit = 8
            ).forEach { hit ->
                val label = when (hit.kind) {
                    "tab" -> "Tab: ${hit.title}"
                    "bookmark" -> "Bookmark: ${hit.title}"
                    else -> "History: ${hit.title}"
                }
                ListItemRow(label, hit.url) {
                    if (hit.kind == "tab" && hit.tabId != null) onSwitchTab(hit.tabId) else onOpenUrl(hit.url)
                }
            }
            Button(onClick = { onOpenUrl(q) }, modifier = Modifier.fillMaxWidth()) {
                Text("Go / Search \"$q\"")
            }
        } else {
            // Quick Page Actions Grid
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = onFindInPage, modifier = Modifier.weight(1f)) { Text("Find") }
                FilledTonalButton(onClick = onReaderMode, modifier = Modifier.weight(1f)) { Text("Reader") }
                FilledTonalButton(onClick = onTranslate, modifier = Modifier.weight(1f)) { Text("Translate") }
            }
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = { onScreenshot(false) }, modifier = Modifier.weight(1f)) { Text("Shot") }
                FilledTonalButton(onClick = { onScreenshot(true) }, modifier = Modifier.weight(1f)) { Text("Full Shot") }
                FilledTonalButton(onClick = onPrint, modifier = Modifier.weight(1f)) { Text("Print/PDF") }
            }
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = onQrCode, modifier = Modifier.weight(1f)) { Text("QR Code") }
                FilledTonalButton(onClick = onCopyCleanUrl, modifier = Modifier.weight(1f)) { Text("Clean Link") }
                FilledTonalButton(onClick = onPip, modifier = Modifier.weight(1f)) { Text("PiP") }
            }
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = onToggleMute, modifier = Modifier.weight(1f)) {
                    Text(if (state.activeTab?.muted == true) "Unmute" else "Mute Tab")
                }
                FilledTonalButton(onClick = onOpenHistory, modifier = Modifier.weight(1f)) { Text("History") }
                FilledTonalButton(onClick = onOpenDownloads, modifier = Modifier.weight(1f)) { Text("Downloads") }
            }
            if (state.settings.mediaSaverEnabled || state.settings.mobileDevToolsEnabled) {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (state.settings.mediaSaverEnabled) {
                        FilledTonalButton(onClick = onOpenMediaSaver, modifier = Modifier.weight(1f)) {
                            Text(stringResource(R.string.cmd_media_saver))
                        }
                    }
                    if (state.settings.mobileDevToolsEnabled) {
                        FilledTonalButton(onClick = onOpenDevTools, modifier = Modifier.weight(1f)) {
                            Text(stringResource(R.string.cmd_devtools))
                        }
                    }
                }
            }
            Text("Tip: Android system Split Screen is supported natively from Recents.", color = MoonMuted, fontSize = 11.sp)
        }
    }
}

@Composable
private fun ListItemRow(title: String, sub: String, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(cs.surfaceVariant)
            .clickable(onClick = onClick)
            .padding(10.dp)
    ) {
        Text(title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(sub, color = MoonMuted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun QrSheet(cleanUrl: String, onCopy: (String) -> Unit) {
    val matrix = remember(cleanUrl) { PrivacyUtils.generateQrMatrix(cleanUrl) }
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text("QR Code for This Page", fontWeight = FontWeight.Bold, fontSize = 18.sp)
        Box(
            modifier = Modifier
                .size(220.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Color.White)
                .padding(14.dp)
        ) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val n = matrix.size
                val cell = size.width / n
                for (r in 0 until n) {
                    for (c in 0 until n) {
                        if (matrix[r][c]) {
                            drawRect(
                                color = Color(0xFF0B0D14),
                                topLeft = Offset(c * cell, r * cell),
                                size = Size(cell + 0.5f, cell + 0.5f)
                            )
                        }
                    }
                }
            }
        }
        Text(cleanUrl, color = MoonMuted, fontSize = 11.sp, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Button(onClick = { onCopy(cleanUrl) }, modifier = Modifier.fillMaxWidth()) { Text("Copy Clean URL") }
    }
}

@Composable
private fun TabsSheet(
    state: BrowserUiState,
    memSummary: Pair<Int, Int>,
    onSwitch: (String) -> Unit,
    onClose: (String) -> Unit,
    onPin: (String) -> Unit,
    onMute: (String) -> Unit,
    onSetGroup: (String, String?) -> Unit,
    onNewTab: () -> Unit,
    onNewIncognito: () -> Unit,
    onNewGhost: () -> Unit,
    onReopenClosed: () -> Unit,
    onReopenClosedAt: (Int) -> Unit = {},
    onDuplicate: (String) -> Unit = {},
    onSleepInactive: () -> Unit,
    organizer: TabOrganizerActions? = null
) {
    val cs = MaterialTheme.colorScheme
    var search by remember { mutableStateOf("") }
    var collapsedGroups by remember { mutableStateOf(emptySet<String>()) }
    val filtered = state.tabs.filter {
        search.isBlank() || it.title.contains(search, true) || it.url.contains(search, true)
    }

    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        // Header: title on its own line, action buttons share a full-width row below so
        // "+ Tab" is never pushed off the right edge on narrow screens or with larger fonts.
        Column {
            Text(stringResource(R.string.tabs_title, state.tabs.size), fontWeight = FontWeight.Bold, fontSize = 18.sp)
            Text(stringResource(R.string.tabs_memory, memSummary.first, memSummary.second), color = MoonMuted, fontSize = 11.sp)
        }
        Spacer(Modifier.height(8.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            val tabActionPadding = PaddingValues(horizontal = 4.dp)
            FilledTonalButton(onClick = onSleepInactive, modifier = Modifier.weight(1f), contentPadding = tabActionPadding) { Text(stringResource(R.string.tabs_sleep), fontSize = 11.sp, maxLines = 1) }
            FilledTonalButton(onClick = onNewGhost, modifier = Modifier.weight(1f), contentPadding = tabActionPadding) { Text("👻 Ghost", fontSize = 11.sp, maxLines = 1) }
            FilledTonalButton(onClick = onNewIncognito, modifier = Modifier.weight(1f), contentPadding = tabActionPadding) { Text(stringResource(R.string.tabs_private), fontSize = 11.sp, maxLines = 1) }
            Button(onClick = onNewTab, modifier = Modifier.weight(1f), contentPadding = tabActionPadding) { Text(stringResource(R.string.tabs_new), fontSize = 11.sp, maxLines = 1) }
        }
        Spacer(Modifier.height(8.dp))
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = search,
                onValueChange = { search = it },
                placeholder = { Text(stringResource(R.string.tabs_search)) },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
            if (state.closedTabsCount > 0) {
                FilledTonalButton(onClick = onReopenClosed) { Text(stringResource(R.string.tab_reopen_closed)) }
            }
        }
        if (state.closedTabs.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            Text(stringResource(R.string.tab_recently_closed), color = MoonMuted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            state.closedTabs.take(6).forEachIndexed { idx, closed ->
                Text(
                    text = closed.title.ifBlank { closed.url },
                    color = cs.onSurface,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onReopenClosedAt(idx) }
                        .padding(vertical = 6.dp)
                )
            }
        }
        Spacer(Modifier.height(10.dp))
        if (filtered.isEmpty() && search.isNotBlank()) {
            Text(stringResource(R.string.tabs_no_match), color = MoonMuted, fontSize = 13.sp)
            Spacer(Modifier.height(8.dp))
        }
        if (state.settings.tabGroupsEnabled && organizer != null) {
            OrganizedTabList(
                state = state,
                query = search,
                collapsedGroups = collapsedGroups,
                onToggleCollapsed = { g -> collapsedGroups = if (g in collapsedGroups) collapsedGroups - g else collapsedGroups + g },
                actions = organizer
            )
            return@Column
        }
        LazyColumn(
            modifier = Modifier.fillMaxWidth().heightIn(max = 400.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            items(filtered, key = { it.id }) { tab ->
                val isActive = tab.id == state.activeTabId
                val grp = BrowserViewModel.TAB_GROUPS.find { it.id == tab.groupId }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(
                            when {
                                tab.incognito -> MoonIncognito.copy(alpha = if (isActive) 0.25f else 0.12f)
                                isActive -> cs.primary.copy(alpha = 0.18f)
                                else -> cs.surfaceVariant
                            }
                        )
                        .border(1.dp, if (isActive) cs.primary else cs.outline, RoundedCornerShape(10.dp))
                        .clickable { onSwitch(tab.id) }
                        .padding(horizontal = 12.dp, vertical = 8.dp)
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (grp != null) {
                            Box(modifier = Modifier.size(10.dp).clip(CircleShape).background(Color(grp.colorHex)))
                            Spacer(Modifier.width(6.dp))
                        }
                        val privateLabel = stringResource(R.string.tabs_private)
                        val sleepingLabel = stringResource(R.string.tabs_sleeping)
                        val prefix = buildString {
                            if (tab.pinned) append("📌 ")
                            if (tab.isGhost) append("[GHOST] ")
                            else if (tab.incognito) append("[$privateLabel] ")
                            else if (tab.sleeping) append("[$sleepingLabel] ")
                            if (tab.muted) append("🔇 ")
                        }
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                prefix + tab.title,
                                color = if (tab.sleeping) MoonMuted else cs.onSurface,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(tab.url, color = MoonMuted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        IconButton(onClick = { onDuplicate(tab.id) }) {
                            Icon(Icons.Default.ContentCopy, contentDescription = stringResource(R.string.tab_duplicate), tint = MoonMuted, modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onPin(tab.id) }) {
                            Icon(Icons.Default.PushPin, contentDescription = stringResource(if (tab.pinned) R.string.tab_unpin else R.string.tab_pin), tint = if (tab.pinned) cs.primary else MoonMuted, modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onMute(tab.id) }) {
                            Icon(if (tab.muted) Icons.Default.VolumeOff else Icons.Default.VolumeUp, contentDescription = stringResource(if (tab.muted) R.string.tab_unmute else R.string.tab_mute), tint = if (tab.muted) MoonWarn else MoonMuted, modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onClose(tab.id) }) {
                            Icon(Icons.Default.Close, contentDescription = stringResource(R.string.tab_close), tint = MoonMuted)
                        }
                    }
                    // Tab Cluster color pills
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(stringResource(R.string.tabs_cluster), color = MoonMuted, fontSize = 10.sp)
                        BrowserViewModel.TAB_GROUPS.forEach { g ->
                            Box(
                                modifier = Modifier
                                    .size(16.dp)
                                    .clip(CircleShape)
                                    .background(Color(g.colorHex))
                                    .border(if (tab.groupId == g.id) 2.dp else 0.dp, Color.White, CircleShape)
                                    .clickable { onSetGroup(tab.id, if (tab.groupId == g.id) null else g.id) }
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
@OptIn(ExperimentalFoundationApi::class)
private fun BookmarksSheet(
    state: BrowserUiState,
    onOpen: (String) -> Unit,
    onOpenNewTab: (String) -> Unit,
    onDelete: (String) -> Unit,
    onOpenHistory: () -> Unit,
    onOpenDownloads: () -> Unit
) {
    val cs = MaterialTheme.colorScheme
    var query by remember { mutableStateOf("") }
    val filtered = state.bookmarks.filter { TabOrganizer.libraryMatches(it.title, it.url, null, query) }
    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(stringResource(R.string.bookmarks_title), fontWeight = FontWeight.Bold, fontSize = 18.sp)
            Row {
                TextButton(onClick = onOpenHistory) { Text(stringResource(R.string.history_title)) }
                TextButton(onClick = onOpenDownloads) { Text(stringResource(R.string.downloads_count, state.downloads.size)) }
            }
        }
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text(stringResource(R.string.bookmarks_search)) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth()
        )
        Spacer(Modifier.height(8.dp))
        if (state.bookmarks.isEmpty()) {
            Text(stringResource(R.string.bookmarks_empty), color = MoonMuted)
        } else if (filtered.isEmpty()) {
            Text(stringResource(R.string.bookmarks_no_match), color = MoonMuted)
        } else {
            LazyColumn(modifier = Modifier.heightIn(max = 380.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(filtered, key = { it.id }) { bm ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .background(cs.surfaceVariant)
                            .combinedClickable(
                                onClick = { onOpen(bm.url) },
                                onLongClick = { onOpenNewTab(bm.url) },
                                onLongClickLabel = stringResource(R.string.open_in_new_tab)
                            )
                            .padding(10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(bm.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(bm.url, color = MoonMuted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        IconButton(onClick = { onDelete(bm.id) }) {
                            Icon(Icons.Default.Delete, contentDescription = stringResource(R.string.bookmark_delete), tint = MoonDanger)
                        }
                    }
                }
            }
        }
    }
}

@Composable
@OptIn(ExperimentalFoundationApi::class)
private fun HistorySheet(
    state: BrowserUiState,
    onOpen: (String) -> Unit,
    onOpenNewTab: (String) -> Unit,
    onClear: () -> Unit
) {
    val cs = MaterialTheme.colorScheme
    var query by remember { mutableStateOf("") }
    var clearArmed by remember { mutableStateOf(false) }
    val filtered = state.history.filter { TabOrganizer.libraryMatches(it.title, it.url, null, query) }
    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.history_title), fontWeight = FontWeight.Bold, fontSize = 18.sp)
            TextButton(onClick = {
                if (!clearArmed) clearArmed = true
                else {
                    clearArmed = false
                    onClear()
                }
            }) {
                Text(
                    stringResource(if (clearArmed) R.string.history_clear_confirm else R.string.history_clear),
                    color = MoonDanger
                )
            }
        }
        OutlinedTextField(value = query, onValueChange = { query = it }, placeholder = { Text(stringResource(R.string.history_search)) }, singleLine = true, modifier = Modifier.fillMaxWidth())
        Spacer(Modifier.height(8.dp))
        if (state.history.isEmpty()) {
            Text(stringResource(R.string.history_empty), color = MoonMuted)
        } else if (filtered.isEmpty()) {
            Text(stringResource(R.string.history_no_match), color = MoonMuted)
        } else {
            LazyColumn(modifier = Modifier.heightIn(max = 360.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(filtered.take(100), key = { it.id }) { item ->
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .background(cs.surfaceVariant)
                            .combinedClickable(
                                onClick = { onOpen(item.url) },
                                onLongClick = { onOpenNewTab(item.url) },
                                onLongClickLabel = stringResource(R.string.open_in_new_tab)
                            )
                            .padding(10.dp)
                    ) {
                        Text(item.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(item.url, color = MoonMuted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

@Composable
private fun DownloadsSheet(
    state: BrowserUiState,
    onCancel: (com.moonbrowser.android.model.DownloadEntry) -> Unit,
    onRetry: (com.moonbrowser.android.model.DownloadEntry) -> Unit,
    onOpen: (com.moonbrowser.android.model.DownloadEntry) -> Unit,
    onShowFolder: () -> Unit,
    onCopyUrl: (com.moonbrowser.android.model.DownloadEntry) -> Unit,
    onRemove: (com.moonbrowser.android.model.DownloadEntry) -> Unit,
    onClearCompleted: () -> Unit
) {
    val cs = MaterialTheme.colorScheme
    val fmt = { n: Long -> if (n < 0) "?" else if (n < 1048576) "%.0f KB".format(n / 1024.0) else "%.1f MB".format(n / 1048576.0) }
    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.downloads_title), fontWeight = FontWeight.Bold, fontSize = 18.sp, modifier = Modifier.weight(1f))
            TextButton(onClick = onShowFolder) { Text(stringResource(R.string.downloads_folder)) }
            if (state.downloads.any { it.status != "downloading" }) TextButton(onClick = onClearCompleted) { Text(stringResource(R.string.downloads_clear_completed)) }
        }
        if (state.downloads.isNotEmpty()) {
            val total = state.downloads.sumOf { maxOf(0L, if (it.totalBytes > 0) it.totalBytes else it.receivedBytes) }
            Text(stringResource(R.string.downloads_items, state.downloads.size, fmt(total)), color = MoonMuted, fontSize = 12.sp)
        }
        Spacer(Modifier.height(8.dp))
        if (state.downloads.isEmpty()) {
            Text(stringResource(R.string.downloads_empty), color = MoonMuted)
        } else {
            LazyColumn(modifier = Modifier.heightIn(max = 420.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(state.downloads, key = { it.id }) { d ->
                    val done = d.status == "completed"
                    val active = d.status == "downloading"
                    Row(
                        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(cs.surfaceVariant)
                            .clickable(enabled = done) { onOpen(d) }.padding(10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            d.filename.substringAfterLast('.', "").uppercase().take(4).ifEmpty { "FILE" },
                            fontSize = 10.sp, fontWeight = FontWeight.Bold, color = MoonMuted,
                            modifier = Modifier.width(40.dp)
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(d.filename, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            val pct = if (d.totalBytes > 0) (d.receivedBytes * 100 / d.totalBytes).toInt() else 0
                            val label = when (d.status) {
                                "downloading" -> stringResource(R.string.downloads_progress, pct, fmt(d.receivedBytes), fmt(d.totalBytes))
                                "completed" -> stringResource(R.string.downloads_completed, fmt(d.totalBytes))
                                "missing" -> stringResource(R.string.downloads_missing)
                                "failed" -> stringResource(R.string.downloads_failed)
                                "cancelled" -> stringResource(R.string.downloads_cancelled)
                                else -> d.status
                            }
                            Text(label, color = if (d.status == "failed" || d.status == "missing") MoonWarn else MoonMuted, fontSize = 11.sp)
                            if (active) {
                                if (d.totalBytes > 0) LinearProgressIndicator(progress = { pct / 100f }, modifier = Modifier.fillMaxWidth().padding(top = 4.dp))
                                else LinearProgressIndicator(modifier = Modifier.fillMaxWidth().padding(top = 4.dp))
                            }
                        }
                        if (done) TextButton(onClick = { onOpen(d) }) { Text(stringResource(R.string.downloads_open)) }
                        if (d.status == "failed" || d.status == "cancelled" || d.status == "missing") {
                            TextButton(onClick = { onRetry(d) }) { Text(stringResource(R.string.download_retry)) }
                        }
                        if (active) TextButton(onClick = { onCancel(d) }) { Text(stringResource(R.string.downloads_cancel), color = MoonDanger) }
                        IconButton(onClick = { onCopyUrl(d) }) { Text("🔗") }
                        if (!active) IconButton(onClick = { onRemove(d) }) { Text("✕", color = MoonMuted) }
                    }
                }
            }
        }
    }
}

@Composable
private fun VaultSheet(
    state: BrowserUiState,
    context: Context,
    biometricAvailable: Boolean,
    onCreateVault: (String, (String) -> Unit) -> Unit,
    onUnlockVault: (String, (String) -> Unit) -> Unit,
    onBiometricUnlock: () -> Unit,
    onEnableBiometric: () -> Unit,
    onDisableBiometric: () -> Unit,
    onLock: () -> Unit,
    onUpsert: (String?, String, String, String, String, String) -> Unit,
    onDelete: (String) -> Unit,
    onAutofill: (VaultEntry) -> Unit,
    onCheckBreach: (VaultEntry) -> Unit,
    onCheckAllBreaches: () -> Unit,
    onImportCsv: () -> Unit,
    onTestPasskeys: () -> Unit,
    onExport: (String) -> Unit,
    onImport: (String) -> Unit
) {
    val cs = MaterialTheme.colorScheme
    var errorMsg by remember { mutableStateOf("") }
    var search by remember { mutableStateOf("") }
    var editing by remember { mutableStateOf<VaultEntry?>(null) }
    var addingNew by remember { mutableStateOf(false) }
    var showGen by remember { mutableStateOf(false) }
    var transferMode by remember { mutableStateOf<String?>(null) }

    val hasTotp = remember(state.vaultEntries) { state.vaultEntries.any { !it.totpSecret.isNullOrBlank() } }
    var totpTick by remember { mutableStateOf(System.currentTimeMillis() / 1000L) }
    LaunchedEffect(state.vaultUnlocked, hasTotp) {
        if (state.vaultUnlocked && hasTotp) {
            while (true) {
                totpTick = System.currentTimeMillis() / 1000L
                delay(1000L)
            }
        }
    }

    val breachedCount = remember(state.vaultEntries, state.breachCounts) {
        state.vaultEntries.count { (state.breachCounts[it.id] ?: it.breachedCount ?: 0L) > 0L }
    }
    val pwdUsage = remember(state.vaultEntries) {
        state.vaultEntries.groupingBy { it.password }.eachCount()
    }

    fun copyText(label: String, text: String, sensitive: Boolean = true) {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        val clip = ClipData.newPlainText(label, text)
        if (sensitive) {
            clip.description.extras = PersistableBundle().apply {
                putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true)
            }
        }
        cm.setPrimaryClip(clip)
        android.widget.Toast.makeText(context, context.getString(R.string.vault_copied, label), android.widget.Toast.LENGTH_SHORT).show()
        if (sensitive) {
            Handler(Looper.getMainLooper()).postDelayed({
                try {
                    val cur = cm.primaryClip?.getItemAt(0)?.text?.toString()
                    if (cur == text) {
                        cm.clearPrimaryClip()
                    }
                } catch (_: Exception) {
                }
            }, 30_000L)
        }
    }

    fun formatTotp(code: String): String = when (code.length) {
        6 -> "${code.substring(0, 3)} ${code.substring(3)}"
        8 -> "${code.substring(0, 4)} ${code.substring(4)}"
        else -> code
    }

    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(stringResource(R.string.vault_title), fontWeight = FontWeight.Bold, fontSize = 18.sp)
            if (state.vaultUnlocked && breachedCount > 0) {
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(MoonDanger.copy(alpha = 0.2f))
                        .border(1.dp, MoonDanger, RoundedCornerShape(999.dp))
                        .padding(horizontal = 8.dp, vertical = 3.dp)
                ) {
                    Text("⚠ $breachedCount Breached", color = MoonDanger, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                }
            }
        }

        if (!state.vaultInitialized) {
            var pw1 by remember { mutableStateOf("") }
            var pw2 by remember { mutableStateOf("") }
            Text("AES-256-GCM + Argon2id local encrypted vault. Never synced to any cloud.", color = MoonMuted, fontSize = 12.sp)
            OutlinedTextField(value = pw1, onValueChange = { pw1 = it }, label = { Text("Master Password (min 8 chars)") }, visualTransformation = PasswordVisualTransformation(), singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(value = pw2, onValueChange = { pw2 = it }, label = { Text("Confirm Password") }, visualTransformation = PasswordVisualTransformation(), singleLine = true, modifier = Modifier.fillMaxWidth())
            if (errorMsg.isNotEmpty()) Text(errorMsg, color = MoonDanger, fontSize = 12.sp)
            Button(
                onClick = {
                    if (pw1 != pw2) errorMsg = "Passwords do not match."
                    else { errorMsg = ""; onCreateVault(pw1) { errorMsg = it } }
                },
                modifier = Modifier.fillMaxWidth()
            ) { Text("Create Encrypted Vault") }
            return
        }

        if (!state.vaultUnlocked) {
            var pw by remember { mutableStateOf("") }
            OutlinedTextField(value = pw, onValueChange = { pw = it }, label = { Text("Master Password") }, visualTransformation = PasswordVisualTransformation(), singleLine = true, modifier = Modifier.fillMaxWidth())
            if (errorMsg.isNotEmpty()) Text(errorMsg, color = MoonDanger, fontSize = 12.sp)
            Button(onClick = { errorMsg = ""; onUnlockVault(pw) { errorMsg = it } }, modifier = Modifier.fillMaxWidth()) { Text("Unlock Vault") }
            if (biometricAvailable && state.vaultBiometricEnabled) {
                FilledTonalButton(onClick = onBiometricUnlock, modifier = Modifier.fillMaxWidth()) {
                    Icon(Icons.Default.Fingerprint, contentDescription = null)
                    Spacer(Modifier.width(8.dp))
                    Text("Unlock with Biometrics")
                }
            }
            return
        }

        if (addingNew || editing != null) {
            var origin by remember { mutableStateOf(editing?.origin ?: (state.activeTab?.url ?: "")) }
            var user by remember { mutableStateOf(editing?.username ?: "") }
            var pass by remember { mutableStateOf(editing?.password ?: "") }
            var totp by remember { mutableStateOf(editing?.totpSecret.orEmpty()) }
            var notes by remember { mutableStateOf(editing?.notes ?: "") }
            var formErr by remember { mutableStateOf("") }
            val (strLabel, strFrac, strBits) = VaultManager.estimatePasswordStrength(pass)
            val strColor = when (strLabel) {
                "Weak" -> MoonDanger
                "Fair" -> MoonWarn
                "Strong" -> cs.primary
                else -> MoonOk
            }
            OutlinedTextField(value = origin, onValueChange = { origin = it }, label = { Text("Site URL") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(value = user, onValueChange = { user = it }, label = { Text("Username / Email") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(value = pass, onValueChange = { pass = it }, label = { Text("Password") }, singleLine = true, modifier = Modifier.weight(1f))
                FilledTonalButton(onClick = { pass = VaultManager.generatePassword() }) { Text("Gen") }
            }
            if (pass.isNotEmpty()) {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    LinearProgressIndicator(progress = { strFrac }, color = strColor, trackColor = cs.outline, modifier = Modifier.weight(1f).height(5.dp).clip(RoundedCornerShape(4.dp)))
                    Text("$strLabel ($strBits bits)", fontSize = 11.sp, color = strColor)
                }
            }
            OutlinedTextField(
                value = totp,
                onValueChange = { totp = it; formErr = "" },
                label = { Text("2FA TOTP Secret (optional — Base32 or otpauth://)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            OutlinedTextField(value = notes, onValueChange = { notes = it }, label = { Text("Notes") }, modifier = Modifier.fillMaxWidth())
            if (formErr.isNotEmpty()) Text(formErr, color = MoonDanger, fontSize = 12.sp)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = {
                    if (origin.isBlank() || pass.isBlank()) {
                        formErr = "Site URL and password are required."
                    } else if (totp.isNotBlank() && VaultManager.generateTotp(totp.trim()) == null) {
                        formErr = "Invalid Base32 or otpauth:// TOTP secret."
                    } else {
                        onUpsert(editing?.id, origin.trim(), user.trim(), pass, notes, totp.trim())
                        editing = null; addingNew = false
                    }
                }) { Text("Save") }
                TextButton(onClick = { editing = null; addingNew = false }) { Text("Cancel") }
            }
            return
        }

        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Button(onClick = { addingNew = true }, contentPadding = PaddingValues(horizontal = 10.dp)) { Text("+ Add", fontSize = 12.sp) }
            FilledTonalButton(onClick = { showGen = !showGen }, contentPadding = PaddingValues(horizontal = 10.dp)) { Text("Gen", fontSize = 12.sp) }
            FilledTonalButton(onClick = onCheckAllBreaches, contentPadding = PaddingValues(horizontal = 10.dp)) { Text("Breaches", fontSize = 12.sp) }
            FilledTonalButton(onClick = onImportCsv, contentPadding = PaddingValues(horizontal = 10.dp)) { Text("CSV", fontSize = 12.sp) }
            TextButton(onClick = onLock) { Text("Lock", fontSize = 12.sp) }
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilledTonalButton(onClick = { transferMode = "export" }, modifier = Modifier.weight(1f), contentPadding = PaddingValues(horizontal = 8.dp)) { Text("Export .moonvault", fontSize = 11.sp) }
            FilledTonalButton(onClick = { transferMode = "import" }, modifier = Modifier.weight(1f), contentPadding = PaddingValues(horizontal = 8.dp)) { Text("Import .moonvault", fontSize = 11.sp) }
        }

        Row(
            modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(cs.surfaceVariant).padding(10.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Passkeys (WebAuthn)", fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
                Text("Native platform WebAuthn passthrough enabled", color = MoonMuted, fontSize = 11.sp)
            }
            TextButton(onClick = onTestPasskeys) { Text("Test", fontSize = 12.sp) }
        }

        if (biometricAvailable) {
            Row(
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(cs.surfaceVariant).padding(10.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("Biometric Unlock (Keystore)", fontSize = 13.sp)
                Switch(checked = state.vaultBiometricEnabled, onCheckedChange = { if (it) onEnableBiometric() else onDisableBiometric() })
            }
        }

        if (showGen) {
            var genMode by remember { mutableStateOf("password") }
            var genLen by remember { mutableStateOf(20f) }
            var genWords by remember { mutableStateOf(4f) }
            var genUp by remember { mutableStateOf(true) }
            var genLo by remember { mutableStateOf(true) }
            var genDg by remember { mutableStateOf(true) }
            var genSy by remember { mutableStateOf(true) }
            var genPwd by remember { mutableStateOf(VaultManager.generatePassword(20)) }
            fun regenerate() {
                genPwd = if (genMode == "passphrase") {
                    VaultManager.generatePassphrase(wordCount = genWords.toInt(), capitalize = genUp, includeNumber = genDg)
                } else {
                    VaultManager.generatePassword(length = genLen.toInt(), uppercase = genUp, lowercase = genLo, digits = genDg, symbols = genSy)
                }
            }
            val (gLabel, gFrac, gBits) = VaultManager.estimatePasswordStrength(genPwd)
            val gColor = when (gLabel) {
                "Weak" -> MoonDanger
                "Fair" -> MoonWarn
                "Strong" -> cs.primary
                else -> MoonOk
            }
            Column(
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(cs.surfaceVariant).padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    FilterChip(selected = genMode == "password", onClick = { genMode = "password"; regenerate() }, label = { Text("Password", fontSize = 11.sp) })
                    FilterChip(selected = genMode == "passphrase", onClick = { genMode = "passphrase"; regenerate() }, label = { Text("Passphrase", fontSize = 11.sp) })
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(genPwd, fontFamily = FontFamily.Monospace, fontSize = 12.sp, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    TextButton(onClick = { copyText("Generated Password", genPwd) }) { Text("Copy") }
                    TextButton(onClick = { regenerate() }) { Text("New") }
                }
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    LinearProgressIndicator(progress = { gFrac }, color = gColor, trackColor = cs.outline, modifier = Modifier.weight(1f).height(5.dp).clip(RoundedCornerShape(4.dp)))
                    Text("$gLabel ($gBits bits)", fontSize = 11.sp, color = gColor)
                }
                if (genMode == "password") {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Len: ${genLen.toInt()}", fontSize = 11.sp, color = MoonMuted)
                        Slider(value = genLen, onValueChange = { genLen = it; regenerate() }, valueRange = 8f..48f, modifier = Modifier.weight(1f))
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        FilterChip(selected = genUp, onClick = { genUp = !genUp; regenerate() }, label = { Text("A-Z", fontSize = 10.sp) })
                        FilterChip(selected = genLo, onClick = { genLo = !genLo; regenerate() }, label = { Text("a-z", fontSize = 10.sp) })
                        FilterChip(selected = genDg, onClick = { genDg = !genDg; regenerate() }, label = { Text("0-9", fontSize = 10.sp) })
                        FilterChip(selected = genSy, onClick = { genSy = !genSy; regenerate() }, label = { Text("!@#", fontSize = 10.sp) })
                    }
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Words: ${genWords.toInt()}", fontSize = 11.sp, color = MoonMuted)
                        Slider(value = genWords, onValueChange = { genWords = it; regenerate() }, valueRange = 3f..8f, steps = 4, modifier = Modifier.weight(1f))
                    }
                }
            }
        }

        if (transferMode != null) {
            var txPw by remember { mutableStateOf("") }
            Column(
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(cs.surfaceVariant).padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Text(if (transferMode == "export") "Export .moonvault (PC/Phone compatible)" else "Import .moonvault", fontWeight = FontWeight.SemiBold)
                OutlinedTextField(value = txPw, onValueChange = { txPw = it }, label = { Text("Transfer Passphrase (min 8 chars)") }, visualTransformation = PasswordVisualTransformation(), singleLine = true, modifier = Modifier.fillMaxWidth())
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = {
                        if (txPw.length >= 8) {
                            if (transferMode == "export") onExport(txPw) else onImport(txPw)
                            transferMode = null
                        }
                    }) { Text(if (transferMode == "export") "Save File" else "Choose File") }
                    TextButton(onClick = { transferMode = null }) { Text("Cancel") }
                }
            }
        }

        OutlinedTextField(value = search, onValueChange = { search = it }, placeholder = { Text(stringResource(R.string.vault_search, state.vaultEntries.size)) }, singleLine = true, modifier = Modifier.fillMaxWidth())
        val filtered = state.vaultEntries.filter {
            search.isBlank() || it.domain.contains(search, true) || it.username.contains(search, true) || it.origin.contains(search, true) || it.notes.contains(search, true)
        }
        if (state.vaultEntries.isEmpty()) {
            Text(stringResource(R.string.vault_empty), color = MoonMuted, fontSize = 13.sp)
        } else if (filtered.isEmpty()) {
            Text(stringResource(R.string.vault_no_match), color = MoonMuted, fontSize = 13.sp)
        }
        LazyColumn(modifier = Modifier.heightIn(max = 280.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(filtered, key = { it.id }) { entry ->
                val brCount = state.breachCounts[entry.id] ?: entry.breachedCount
                val isWeak = VaultManager.estimatePasswordStrength(entry.password).first == "Weak"
                val isReused = (pwdUsage[entry.password] ?: 0) > 1
                val totpCode = remember(entry.totpSecret, totpTick) {
                    val sec = entry.totpSecret
                    if (!sec.isNullOrBlank()) VaultManager.generateTotp(sec, totpTick) else null
                }
                Column(
                    modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(cs.surfaceVariant).padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                        Text(entry.domain.ifBlank { entry.origin }, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            if (brCount != null) {
                                Text(
                                    if (brCount > 0L) "⚠ Breached ($brCount)" else "✓ Safe",
                                    color = if (brCount > 0L) MoonDanger else MoonOk,
                                    fontSize = 10.sp,
                                    fontWeight = FontWeight.Bold
                                )
                            }
                            if (isWeak) Text("Weak", color = MoonWarn, fontSize = 10.sp, fontWeight = FontWeight.SemiBold)
                            if (isReused) Text("Reused", color = MoonWarn, fontSize = 10.sp, fontWeight = FontWeight.SemiBold)
                        }
                    }
                    Text(entry.username.ifBlank { "(no username)" }, color = MoonMuted, fontSize = 12.sp)
                    if (totpCode != null) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(6.dp))
                                .background(cs.primary.copy(alpha = 0.12f))
                                .padding(horizontal = 8.dp, vertical = 4.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("2FA", fontSize = 10.sp, color = MoonMuted, fontWeight = FontWeight.SemiBold)
                            Text(formatTotp(totpCode.code), fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold, fontSize = 14.sp, color = cs.onSurface)
                            Text("${totpCode.remainingSecs}s", fontSize = 11.sp, color = if (totpCode.remainingSecs <= 5) MoonWarn else MoonMuted)
                            Spacer(Modifier.weight(1f))
                            TextButton(
                                onClick = { copyText("2FA Code", totpCode.code) },
                                contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp)
                            ) { Text("Copy 2FA", fontSize = 11.sp) }
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        Button(onClick = { onAutofill(entry) }, contentPadding = PaddingValues(horizontal = 8.dp)) { Text("Fill", fontSize = 11.sp) }
                        FilledTonalButton(onClick = { copyText("Password", entry.password) }, contentPadding = PaddingValues(horizontal = 8.dp)) { Text("Pass", fontSize = 11.sp) }
                        FilledTonalButton(onClick = { onCheckBreach(entry) }, contentPadding = PaddingValues(horizontal = 8.dp)) { Text("HIBP", fontSize = 11.sp) }
                        TextButton(onClick = { editing = entry }) { Text("Edit", fontSize = 11.sp) }
                        var confirmDelete by remember(entry.id) { mutableStateOf(false) }
                        TextButton(onClick = {
                            if (!confirmDelete) confirmDelete = true else onDelete(entry.id)
                        }) { Text(stringResource(if (confirmDelete) R.string.vault_delete_confirm else R.string.vault_delete), color = MoonDanger, fontSize = 11.sp) }
                    }
                }
            }
        }
    }
}

@Composable
private fun LocalSyncSheet(
    state: BrowserUiState,
    onScanQr: () -> Unit,
    onOpenVault: () -> Unit,
    onSyncNow: (String, Boolean, Boolean, Boolean, Boolean) -> Unit,
    onToggleLanDiscovery: (Boolean) -> Unit,
    onResyncPeer: (com.moonbrowser.android.storage.DiscoveredLanPeer, Boolean, Boolean, Boolean) -> Unit,
    onForgetPeer: (String) -> Unit
) {
    val cs = MaterialTheme.colorScheme
    var pairingInput by remember(state.pendingSyncCode) { mutableStateOf(state.pendingSyncCode.orEmpty()) }
    var includeBookmarks by remember { mutableStateOf(true) }
    var includeTabs by remember { mutableStateOf(true) }
    var includePasswords by remember(state.vaultUnlocked) { mutableStateOf(state.vaultUnlocked) }
    var rememberPeer by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Text("Local Wi-Fi Sync (PC ↔ Phone)", fontWeight = FontWeight.Bold, fontSize = 18.sp)
        Text(
            "End-to-end encrypted (AES-256-GCM) over your local Wi-Fi only. Zero cloud servers, zero accounts.",
            color = MoonMuted,
            fontSize = 12.sp
        )

        Button(
            onClick = onScanQr,
            enabled = !state.syncingWifi,
            modifier = Modifier.fillMaxWidth()
        ) {
            Icon(Icons.Default.QrCodeScanner, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text("Scan QR Code from PC (Camera)")
        }

        OutlinedTextField(
            value = pairingInput,
            onValueChange = { pairingInput = it },
            label = { Text("Or Paste Pairing Code / moonsync:// URI") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth()
        )

        SettingSwitch("Sync Bookmarks", includeBookmarks) { includeBookmarks = it }
        SettingSwitch("Sync Open Tabs (lazy-loaded)", includeTabs) { includeTabs = it }
        SettingSwitch(
            if (state.vaultUnlocked) "Sync Passwords & 2FA Vault (Unlocked ✓)" else "Sync Passwords (Unlock Vault first)",
            includePasswords && state.vaultUnlocked
        ) {
            if (state.vaultUnlocked) includePasswords = it
        }
        SettingSwitch("Remember paired device for LAN re-sync", rememberPeer) { rememberPeer = it }
        if (!state.vaultUnlocked) {
            TextButton(onClick = onOpenVault, modifier = Modifier.fillMaxWidth()) {
                Text("Unlock Vault to Include Passwords", fontSize = 12.sp)
            }
        }

        state.lastSyncSummary?.let { msg ->
            Text(
                msg,
                fontSize = 12.sp,
                color = if (msg.startsWith("Synced")) MoonOk else MoonDanger
            )
        }

        Button(
            onClick = { onSyncNow(pairingInput, includeBookmarks, includePasswords && state.vaultUnlocked, includeTabs, rememberPeer) },
            enabled = !state.syncingWifi && pairingInput.isNotBlank() && (includeBookmarks || includeTabs || (includePasswords && state.vaultUnlocked)),
            modifier = Modifier.fillMaxWidth()
        ) {
            Text(if (state.syncingWifi) "Syncing Encrypted..." else "Sync Now Over Local Wi-Fi")
        }

        HorizontalDivider(color = cs.outline.copy(alpha = 0.25f))
        Text("LAN Peer Discovery (Opt-In)", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
        Text(
            "Strictly opt-in. Runs only while this Sync sheet is open and stops immediately when closed.",
            color = MoonMuted,
            fontSize = 11.sp
        )
        SettingSwitch(
            if (state.lanDiscoveryActive) "Discover remembered devices on Wi-Fi (Active)" else "Discover remembered devices on Wi-Fi",
            state.lanDiscoveryEnabled
        ) { onToggleLanDiscovery(it) }

        if (state.pairedSyncPeers.isEmpty()) {
            Text(
                "No paired devices saved yet. Enable \"Remember paired device\" during QR pairing to add one.",
                color = MoonMuted,
                fontSize = 11.sp
            )
        } else {
            state.pairedSyncPeers.forEach { peer ->
                val live = state.discoveredLanPeers[peer.deviceId]
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(cs.surfaceVariant.copy(alpha = 0.4f), RoundedCornerShape(10.dp))
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(peer.deviceName, fontWeight = FontWeight.SemiBold, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            if (live != null) "Nearby on LAN (" + live.lanIp + ")" else "Remembered · Waiting for peer on Wi-Fi",
                            color = if (live != null) MoonOk else MoonMuted,
                            fontSize = 11.sp
                        )
                    }
                    if (live != null) {
                        FilledTonalButton(
                            onClick = { onResyncPeer(live, includeBookmarks, includePasswords && state.vaultUnlocked, includeTabs) },
                            enabled = !state.syncingWifi,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)
                        ) {
                            Text("Re-Sync", fontSize = 11.sp)
                        }
                    }
                    TextButton(
                        onClick = { onForgetPeer(peer.deviceId) },
                        contentPadding = PaddingValues(horizontal = 6.dp, vertical = 4.dp)
                    ) {
                        Text("Forget", fontSize = 11.sp, color = MoonDanger)
                    }
                }
            }
        }

        Text(
            "Tip: You can also point your phone's built-in Camera directly at MoonBrowser PC's QR code.",
            color = MoonMuted,
            fontSize = 11.sp
        )
    }
}

@Composable
private fun SettingsSheet(
    state: BrowserUiState,
    onSave: (BrowserSettings) -> Unit,
    onRefreshLists: () -> Unit,
    onCheckUpdates: () -> Unit,
    onOpenDownloads: () -> Unit,
    onOpenPrivateDns: () -> Unit,
    onRequestDefaultBrowser: () -> Unit,
    onImportBookmarks: () -> Unit,
    onOpenWelcome: () -> Unit,
    onOpenLocalSync: () -> Unit,
    onSaveUserscript: (String) -> Unit = {},
    onEditUserscript: (String, String) -> Unit = { _, _ -> },
    onGetUserscriptSource: (String) -> String? = { null },
    onToggleUserscript: (String, Boolean) -> Unit = { _, _ -> },
    onDeleteUserscript: (String) -> Unit = {},
    onLiveSettings: (BrowserSettings) -> Unit = {},
    onExportBookmarksHtml: () -> Unit = {},
    onExportBackupJson: () -> Unit = {},
    onImportBackup: () -> Unit = {},
    onCreateProfile: (String) -> Unit = {},
    onSwitchProfile: (String) -> Unit = {},
    onRenameProfile: (String, String) -> Unit = { _, _ -> },
    onDeleteProfile: (String) -> Unit = {},
    onInstallUserscriptFromUrl: (String) -> Unit = {},
    onInstallPreset: (String) -> Unit = {},
    onRemovePreset: (String) -> Unit = {},
    onToggleLanSyncHost: (Boolean, String) -> Unit = { _, _ -> },
    onLanSyncPull: (String, String) -> Unit = { _, _ -> },
    onLanSyncPush: (String, String) -> Unit = { _, _ -> }
) {
    val cs = MaterialTheme.colorScheme
    val liveContext = LocalContext.current
    var engine by remember(state.settings) { mutableStateOf(state.settings.searchEngine) }
    var customUrl by remember(state.settings) { mutableStateOf(state.settings.customSearchUrl) }
    var homepage by remember(state.settings) { mutableStateOf(state.settings.homepage) }
    var httpsOnly by remember(state.settings) { mutableStateOf(state.settings.httpsOnly) }
    var adblock by remember(state.settings) { mutableStateOf(state.settings.adblockEnabled) }
    var annoyances by remember(state.settings) { mutableStateOf(state.settings.annoyancesEnabled) }
    var easyPrivacy by remember(state.settings) { mutableStateOf(state.settings.easyPrivacyEnabled) }
    var privLists by remember(state.settings) { mutableStateOf(state.settings.privacyListsEnabled) }
    var cookieBanners by remember(state.settings) { mutableStateOf(state.settings.cookieBannersEnabled) }
    var fpProtect by remember(state.settings) { mutableStateOf(state.settings.fingerprintingProtection) }
    var stripParams by remember(state.settings) { mutableStateOf(state.settings.stripTrackingParams) }
    var redirectAmp by remember(state.settings) { mutableStateOf(state.settings.redirectAmp) }
    var blockAutoplay by remember(state.settings) { mutableStateOf(state.settings.blockAutoplaySound) }
    var sleepMin by remember(state.settings) { mutableStateOf(state.settings.sleepTimeoutMinutes) }
    var restoreTabs by remember(state.settings) { mutableStateOf(state.settings.restoreTabsOnStartup) }
    var themePreset by remember(state.settings) { mutableStateOf(state.settings.themePreset) }
    var accentHex by remember(state.settings) { mutableStateOf(state.settings.accentHex) }
    var highContrast by remember(state.settings) { mutableStateOf(state.settings.highContrast) }
    var uiSounds by remember(state.settings) { mutableStateOf(state.settings.uiSoundsEnabled) }
    var hoverConv by remember(state.settings) { mutableStateOf(state.settings.hoverConverterEnabled) }
    var translateLang by remember(state.settings) { mutableStateOf(state.settings.translateTargetLang) }
    var proxyMode by remember(state.settings) { mutableStateOf(state.settings.proxyMode) }
    var proxyHost by remember(state.settings) { mutableStateOf(state.settings.proxyHost) }
    var proxyPort by remember(state.settings) { mutableStateOf(if (state.settings.proxyPort > 0) state.settings.proxyPort.toString() else "") }
    var searchQuery by remember { mutableStateOf("") }

    val q = searchQuery.trim().lowercase()
    fun matches(vararg keywords: String): Boolean = q.isEmpty() || keywords.any { it.contains(q) }
    val showSetup = matches("setup", "default", "browser", "import", "bookmarks", "welcome", "wizard", "sync", "wifi", "qr", "pair", "pc")
    val showAppearance = matches("theme", "accent", "appearance", "dark", "high contrast", "contrast", "accessibility", "sound", "converter", "currency", "unit", "zoom")
    val showPrivacy = matches("privacy", "shield", "adblock", "ads", "tracker", "easyprivacy", "ublock", "adguard", "urlhaus", "cookie", "banner", "annoyance", "fingerprint", "farbling", "amp", "autoplay", "https", "dns")
    val showNetwork = matches("network", "proxy", "socks5", "http", "tor", "orbot", "vpn", "filter", "rules", "lists")
    val showSearchSleep = matches("search", "engine", "google", "ddg", "duckduckgo", "startpage", "bing", "homepage", "newtab", "translate", "sleep", "lazy", "startup", "tabs")
    val showUpdates = matches("update", "updates", "version", "manifest", "apk", "release", "check")
    val showWaveOne = waveOneSettingsMatch(searchQuery)
    val showWaveTwo = waveTwoSettingsMatch(searchQuery)
    val showWaveThree = waveThreeSettingsMatch(searchQuery)
    val showWaveFour = waveFourSettingsMatch(searchQuery)
    val anyMatches = showSetup || showAppearance || showPrivacy || showNetwork || showSearchSleep || showUpdates || showWaveOne || showWaveTwo || showWaveThree || showWaveFour

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Text("Settings · MoonBrowser v${state.appVersion} by birmurat", fontWeight = FontWeight.Bold, fontSize = 17.sp)

        OutlinedTextField(
            value = searchQuery,
            onValueChange = { searchQuery = it },
            placeholder = { Text(stringResource(R.string.settings_search), fontSize = 13.sp) },
            leadingIcon = { Icon(Icons.Default.Search, contentDescription = stringResource(R.string.settings_search), modifier = Modifier.size(18.dp)) },
            trailingIcon = if (searchQuery.isNotEmpty()) {
                {
                    IconButton(onClick = { searchQuery = "" }) {
                        Icon(Icons.Default.Close, contentDescription = stringResource(R.string.settings_clear_search), modifier = Modifier.size(18.dp))
                    }
                }
            } else null,
            singleLine = true,
            modifier = Modifier.fillMaxWidth()
        )

        if (!anyMatches) {
            Text(
                stringResource(R.string.settings_no_match, searchQuery),
                color = MoonMuted,
                fontSize = 13.sp,
                modifier = Modifier.padding(vertical = 12.dp)
            )
        }

        if (showSetup) {
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                FilledTonalButton(
                    onClick = onRequestDefaultBrowser,
                    enabled = !state.isDefaultBrowser,
                    modifier = Modifier.weight(1f)
                ) {
                    Text(if (state.isDefaultBrowser) "Default ✓" else "Set as Default", fontSize = 12.sp)
                }
                FilledTonalButton(onClick = onImportBookmarks, modifier = Modifier.weight(1f)) {
                    Text("Import Bookmarks", fontSize = 12.sp)
                }
            }
            TextButton(onClick = onOpenWelcome, modifier = Modifier.fillMaxWidth()) {
                Text("Run Welcome & Import Wizard", fontSize = 12.sp)
            }


            FilledTonalButton(onClick = onOpenLocalSync, modifier = Modifier.fillMaxWidth()) {
                Text("Local Wi-Fi Sync (PC ↔ Phone via QR)", fontSize = 12.sp)
            }
        }

        if (showAppearance) {
            Text("Theme, Accent & Accessibility", fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf(
                    Triple("moon_purple", "Moon", "#7C8CFF"),
                    Triple("eclipse_red", "Eclipse Red", "#FA1E4E"),
                    Triple("nebula_teal", "Nebula Teal", "#00E5C0")
                ).forEach { (id, label, hex) ->
                    FilterChip(
                        selected = themePreset == id || (id == "eclipse_red" && themePreset == "gx_red") || (id == "nebula_teal" && themePreset == "cyber_teal"),
                        onClick = { themePreset = id; accentHex = hex },
                        label = { Text(label, fontSize = 12.sp) }
                    )
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Accent:", fontSize = 12.sp, color = MoonMuted)
                listOf("#7C8CFF", "#FA1E4E", "#00E5C0", "#F5B942", "#B56BFF", "#3AD29F").forEach { hex ->
                    Box(
                        modifier = Modifier
                            .size(24.dp)
                            .clip(CircleShape)
                            .background(parseHexColor(hex))
                            .border(if (accentHex.equals(hex, true)) 2.dp else 0.dp, Color.White, CircleShape)
                            .semantics {
                                contentDescription = "Accent color $hex"
                                role = Role.Button
                            }
                            .clickable { accentHex = hex }
                    )
                }
            }

            SettingSwitch("High-Contrast Dark Mode (Accessibility)", highContrast) { highContrast = it }
            SettingSwitch("Subtle UI Sounds (OFF by default)", uiSounds) { uiSounds = it }
            SettingSwitch("Currency & Unit Selection Converter (OFF by default)", hoverConv) { hoverConv = it }
        }

        if (showPrivacy) {
            HorizontalDivider(color = cs.outline)
            Text("Privacy & Tracker Shield", fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
            SettingSwitch("Enable Moon Shield (Ads + Trackers)", adblock) { adblock = it }
            SettingSwitch("EasyPrivacy", easyPrivacy) { easyPrivacy = it }
            SettingSwitch("uBlock Privacy, AdGuard Tracking & URLhaus", privLists) { privLists = it }
            SettingSwitch("Cookie Banner Auto-Reject / Hide", cookieBanners) { cookieBanners = it }
            SettingSwitch("Annoyances & Promo Blocker", annoyances) { annoyances = it }
            SettingSwitch("Fingerprinting Farbling", fpProtect) { fpProtect = it }
            SettingSwitch("Strip Tracking Params & Redirects", stripParams) { stripParams = it }
            SettingSwitch("Auto-Redirect AMP to Canonical", redirectAmp) { redirectAmp = it }
            SettingSwitch("Block Autoplay Video with Sound", blockAutoplay) { blockAutoplay = it }
            SettingSwitch("HTTPS-Only Mode (proceed prompt)", httpsOnly) { httpsOnly = it }

            FilledTonalButton(onClick = onOpenPrivateDns, modifier = Modifier.fillMaxWidth()) {
                Text("Android Private DNS (DoT/DoH System Settings)")
            }
        }

        if (showNetwork) {
            HorizontalDivider(color = cs.outline)
            Text("Network & Proxy (Optional — VPN / Orbot Tor)", fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf("off" to "Off", "socks5" to "SOCKS5", "http" to "HTTP").forEach { (id, label) ->
                    FilterChip(selected = proxyMode == id, onClick = { proxyMode = id }, label = { Text(label, fontSize = 12.sp) })
                }
            }
            if (proxyMode != "off") {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    OutlinedTextField(
                        value = proxyHost,
                        onValueChange = { proxyHost = it },
                        label = { Text("Host (e.g. 127.0.0.1)") },
                        singleLine = true,
                        modifier = Modifier.weight(2f)
                    )
                    OutlinedTextField(
                        value = proxyPort,
                        onValueChange = { proxyPort = it.filter { ch -> ch.isDigit() } },
                        label = { Text("Port") },
                        singleLine = true,
                        modifier = Modifier.weight(1f)
                    )
                }
                Text("Tip: Use SOCKS5 127.0.0.1:9050 with Orbot for Tor routing, or your VPN's proxy.", color = MoonMuted, fontSize = 11.sp)
            }

            Text("Filter rules: ${state.adblockMeta.totalRules} (${state.adblockMeta.loadedLists.size} lists)", color = MoonMuted, fontSize = 12.sp)
            FilledTonalButton(onClick = onRefreshLists, modifier = Modifier.fillMaxWidth()) {
                Text("Update Filter Lists Now")
            }
        }

        if (showSearchSleep) {
            HorizontalDivider(color = cs.outline)
            Text("Search, Startup & Auto-Sleep", fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf("google" to "Google", "duckduckgo" to "DDG", "startpage" to "Startpage", "bing" to "Bing").forEach { (id, label) ->
                    FilterChip(selected = engine == id, onClick = { engine = id }, label = { Text(label, fontSize = 12.sp) })
                }
            }
            OutlinedTextField(value = homepage, onValueChange = { homepage = it }, label = { Text("Homepage / New Tab") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            if (engine == "custom") {
                OutlinedTextField(value = customUrl, onValueChange = { customUrl = it }, label = { Text("Custom Search URL (%s)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, modifier = Modifier.horizontalScroll(rememberScrollState())) {
                Text("Translate:", fontSize = 12.sp, color = MoonMuted)
                SupportedLanguages.ALL.forEach { (l, name) ->
                    FilterChip(selected = SupportedLanguages.sanitize(translateLang) == l, onClick = { translateLang = l }, label = { Text(name, fontSize = 11.sp) })
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Sleep:", fontSize = 12.sp, color = MoonMuted)
                listOf(1 to "1m", 5 to "5m", 15 to "15m", 0 to "Off").forEach { (mins, label) ->
                    FilterChip(selected = sleepMin == mins, onClick = { sleepMin = mins }, label = { Text(label, fontSize = 11.sp) })
                }
            }
            SettingSwitch("Lazy-load tabs on startup", restoreTabs) { restoreTabs = it }
        }

        WaveOneSettingsSection(
            query = searchQuery,
            backgroundPlayback = state.settings.backgroundPlaybackEnabled,
            keepLinksInBrowser = state.settings.keepLinksInBrowser,
            hideOpenInAppBanners = state.settings.hideOpenInAppBanners,
            bottomToolbar = state.settings.bottomToolbarEnabled,
            toolbarButtons = ToolbarConfig.sanitize(state.settings.toolbarButtons),
            onBackgroundPlayback = { on ->
                if (on) requestNotificationPermissionIfNeeded(liveContext)
                onLiveSettings(state.settings.copy(backgroundPlaybackEnabled = on))
            },
            onKeepLinksInBrowser = { on -> onLiveSettings(state.settings.copy(keepLinksInBrowser = on)) },
            onHideOpenInAppBanners = { on -> onLiveSettings(state.settings.copy(hideOpenInAppBanners = on)) },
            onBottomToolbar = { on -> onLiveSettings(state.settings.copy(bottomToolbarEnabled = on)) },
            onToolbarButtons = { list -> onLiveSettings(state.settings.copy(toolbarButtons = list)) },
            translateAvailable = state.settings.pageTranslateEnabled
        )

        WaveTwoSettingsSection(
            query = searchQuery,
            settings = state.settings,
            onLiveSettings = onLiveSettings,
            onExportBookmarksHtml = onExportBookmarksHtml,
            onExportBackupJson = onExportBackupJson,
            onImportBackup = onImportBackup
        )

        WaveThreeSettingsSection(
            query = searchQuery,
            settings = state.settings,
            userscripts = state.userscripts,
            profiles = state.profiles,
            activeProfileId = state.activeProfileId,
            onLiveSettings = onLiveSettings,
            onSaveUserscript = onSaveUserscript,
            onEditUserscript = onEditUserscript,
            onGetUserscriptSource = onGetUserscriptSource,
            onToggleUserscript = onToggleUserscript,
            onDeleteUserscript = onDeleteUserscript,
            onCreateProfile = onCreateProfile,
            onSwitchProfile = onSwitchProfile,
            onRenameProfile = onRenameProfile,
            onDeleteProfile = onDeleteProfile,
            onInstallUserscriptFromUrl = onInstallUserscriptFromUrl,
            onInstallPreset = onInstallPreset,
            onRemovePreset = onRemovePreset
        )

        WaveFourSettingsSection(
            query = searchQuery,
            settings = state.settings,
            isHosting = state.lanSyncHosting,
            hostAddress = state.lanSyncHostAddress,
            syncStatus = state.lanSyncStatus,
            syncBusy = state.lanSyncBusy,
            onLiveSettings = onLiveSettings,
            onToggleHost = onToggleLanSyncHost,
            onSyncPull = onLanSyncPull,
            onSyncPush = onLanSyncPush
        )

        if (showUpdates) {
            HorizontalDivider(color = cs.outline)
            Text("Updates (v${state.appVersion})", fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
            Text("MoonBrowser checks for a new version once per launch (never in Ghost mode).", fontSize = 12.sp, color = MoonMuted)
            state.updateCheckResult?.let { res ->
                if (res.status != "update_available") {
                    Text(res.message, fontSize = 12.sp, color = if (res.status == "error") MoonWarn else MoonMuted)
                }
            }
            FilledTonalButton(
                onClick = onCheckUpdates,
                enabled = !state.checkingForUpdates,
                modifier = Modifier.fillMaxWidth()
            ) {
                Text(if (state.checkingForUpdates) "Checking..." else "Check for Updates")
            }
        }

        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = {
                    onSave(
                        BrowserSettings(
                            searchEngine = engine,
                            customSearchUrl = customUrl.trim(),
                            homepage = homepage.trim().ifEmpty { "moon://newtab" },
                            httpsOnly = httpsOnly,
                            adblockEnabled = adblock,
                            annoyancesEnabled = annoyances,
                            easyPrivacyEnabled = easyPrivacy,
                            privacyListsEnabled = privLists,
                            cookieBannersEnabled = cookieBanners,
                            fingerprintingProtection = fpProtect,
                            stripTrackingParams = stripParams,
                            redirectAmp = redirectAmp,
                            blockAutoplaySound = blockAutoplay,
                            sleepTimeoutMinutes = sleepMin,
                            restoreTabsOnStartup = restoreTabs,
                            themePreset = themePreset,
                            accentHex = accentHex,
                            highContrast = highContrast,
                            uiSoundsEnabled = uiSounds,
                            hoverConverterEnabled = hoverConv,
                            translateTargetLang = translateLang,
                            proxyMode = proxyMode,
                            proxyHost = proxyHost.trim(),
                            proxyPort = proxyPort.toIntOrNull()?.coerceIn(0, 65535) ?: 0,
                            onboardingCompleted = state.settings.onboardingCompleted,
                            defaultBrowserPromptDismissed = state.settings.defaultBrowserPromptDismissed,
                            skippedUpdateVersion = state.settings.skippedUpdateVersion,
                            v11Migrated = true,
                            backgroundPlaybackEnabled = state.settings.backgroundPlaybackEnabled,
                            keepLinksInBrowser = state.settings.keepLinksInBrowser,
                            hideOpenInAppBanners = state.settings.hideOpenInAppBanners,
                            bottomToolbarEnabled = state.settings.bottomToolbarEnabled,
                            toolbarButtons = state.settings.toolbarButtons
                        )
                    )
                },
                modifier = Modifier.weight(1f)
            ) { Text("Save Settings") }
            FilledTonalButton(onClick = onOpenDownloads) { Text("Downloads") }
        }
    }
}

@Composable
private fun SettingSwitch(label: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(label, fontSize = 13.sp, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun UpdateDialog(
    res: com.moonbrowser.android.storage.AppUpdateCheckResult,
    progress: Pair<Long, Long>?,
    error: String?,
    onUpdateNow: () -> Unit,
    onSkip: () -> Unit,
    onLater: () -> Unit,
    onCancel: () -> Unit,
    onOpenPage: () -> Unit
) {
    val mb = { n: Long -> "%.1f MB".format(n / 1048576.0) }
    AlertDialog(
        onDismissRequest = { if (progress == null) onLater() },
        containerColor = MaterialTheme.colorScheme.surface,
        title = { Text("Update available", fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("v${res.currentVersion}  →  v${res.latestVersion ?: ""}", fontWeight = FontWeight.SemiBold)
                if (!res.notes.isNullOrBlank()) {
                    // Plain text only, never HTML.
                    Text(
                        res.notes, fontSize = 12.sp, color = MoonMuted,
                        modifier = Modifier.heightIn(max = 180.dp).verticalScroll(rememberScrollState())
                    )
                }
                if (progress != null) {
                    val (done, total) = progress
                    if (total > 0) {
                        LinearProgressIndicator(progress = { (done.toFloat() / total).coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth())
                        Text("${(done * 100 / total)}% · ${mb(done)} of ${mb(total)}", fontSize = 12.sp, color = MoonMuted)
                    } else {
                        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                        Text(mb(done), fontSize = 12.sp, color = MoonMuted)
                    }
                }
                if (error != null) Text(error, fontSize = 12.sp, color = MoonWarn)
            }
        },
        confirmButton = {
            if (progress != null) {
                TextButton(onClick = onCancel) { Text("Cancel") }
            } else {
                Column(horizontalAlignment = Alignment.End) {
                    Button(onClick = onUpdateNow) { Text("Update now") }
                    TextButton(onClick = onSkip) { Text("Skip this version") }
                    TextButton(onClick = onLater) { Text("Ask again next time") }
                    if (error != null) TextButton(onClick = onOpenPage) { Text("Open release page") }
                }
            }
        }
    )
}
