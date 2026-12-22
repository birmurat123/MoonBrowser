package com.moonbrowser.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.automirrored.filled.MenuBook
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Bookmarks
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.FindInPage
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Translate
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.moonbrowser.android.R
import com.moonbrowser.android.ui.theme.MoonMuted

/** State and actions the configurable bottom toolbar needs from the browser screen. */
class ToolbarActions(
    val canGoBack: Boolean,
    val canGoForward: Boolean,
    val loading: Boolean,
    val tabCount: Int,
    val forceDarkActive: Boolean,
    val onBack: () -> Unit,
    val onForward: () -> Unit,
    val onReloadOrStop: () -> Unit,
    val onHome: () -> Unit,
    val onNewTab: () -> Unit,
    val onTabs: () -> Unit,
    val onShare: () -> Unit,
    val onBookmarks: () -> Unit,
    val onFind: () -> Unit,
    val onReader: () -> Unit,
    val onForceDark: () -> Unit,
    val onSettings: () -> Unit,
    val onTranslate: () -> Unit = {},
)

@Composable
fun toolbarButtonLabel(id: String): String = stringResource(
    when (id) {
        ToolbarConfig.BACK -> R.string.toolbar_btn_back
        ToolbarConfig.FORWARD -> R.string.toolbar_btn_forward
        ToolbarConfig.RELOAD -> R.string.toolbar_btn_reload
        ToolbarConfig.HOME -> R.string.toolbar_btn_home
        ToolbarConfig.NEW_TAB -> R.string.toolbar_btn_new_tab
        ToolbarConfig.TABS -> R.string.toolbar_btn_tabs
        ToolbarConfig.SHARE -> R.string.toolbar_btn_share
        ToolbarConfig.BOOKMARKS -> R.string.toolbar_btn_bookmarks
        ToolbarConfig.FIND -> R.string.toolbar_btn_find
        ToolbarConfig.READER -> R.string.toolbar_btn_reader
        ToolbarConfig.FORCE_DARK -> R.string.toolbar_btn_force_dark
        ToolbarConfig.TRANSLATE -> R.string.toolbar_btn_translate
        else -> R.string.toolbar_btn_settings
    }
)

/** Row of user-selected action buttons shown under the address bar in bottom-toolbar mode. */
@Composable
fun ConfigurableToolbarRow(buttons: List<String>, actions: ToolbarActions) {
    if (buttons.isEmpty()) return
    val cs = MaterialTheme.colorScheme
    val scroll = buttons.size > 7
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(48.dp)
            .then(if (scroll) Modifier.horizontalScroll(rememberScrollState()) else Modifier)
            .padding(horizontal = 2.dp),
        horizontalArrangement = if (scroll) Arrangement.spacedBy(4.dp) else Arrangement.SpaceEvenly,
        verticalAlignment = Alignment.CenterVertically
    ) {
        buttons.forEach { id ->
            val label = toolbarButtonLabel(id)
            if (id == ToolbarConfig.TABS) {
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .clip(RoundedCornerShape(9.dp))
                        .background(cs.surfaceVariant)
                        .border(1.dp, cs.outline, RoundedCornerShape(9.dp))
                        .semantics {
                            contentDescription = label
                            role = Role.Button
                        }
                        .clickable { actions.onTabs() },
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = actions.tabCount.toString(),
                        color = cs.onSurface,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1
                    )
                }
                return@forEach
            }
            val enabled = when (id) {
                ToolbarConfig.BACK -> actions.canGoBack
                ToolbarConfig.FORWARD -> actions.canGoForward
                else -> true
            }
            val tint = when {
                !enabled -> MoonMuted.copy(alpha = 0.4f)
                id == ToolbarConfig.FORCE_DARK && actions.forceDarkActive -> cs.primary
                id == ToolbarConfig.SETTINGS -> cs.primary
                else -> cs.onSurface
            }
            IconButton(
                onClick = {
                    when (id) {
                        ToolbarConfig.BACK -> actions.onBack()
                        ToolbarConfig.FORWARD -> actions.onForward()
                        ToolbarConfig.RELOAD -> actions.onReloadOrStop()
                        ToolbarConfig.HOME -> actions.onHome()
                        ToolbarConfig.NEW_TAB -> actions.onNewTab()
                        ToolbarConfig.SHARE -> actions.onShare()
                        ToolbarConfig.BOOKMARKS -> actions.onBookmarks()
                        ToolbarConfig.FIND -> actions.onFind()
                        ToolbarConfig.READER -> actions.onReader()
                        ToolbarConfig.FORCE_DARK -> actions.onForceDark()
                        ToolbarConfig.SETTINGS -> actions.onSettings()
                        ToolbarConfig.TRANSLATE -> actions.onTranslate()
                    }
                },
                enabled = enabled
            ) {
                val icon = when (id) {
                    ToolbarConfig.BACK -> Icons.AutoMirrored.Filled.ArrowBack
                    ToolbarConfig.FORWARD -> Icons.AutoMirrored.Filled.ArrowForward
                    ToolbarConfig.RELOAD -> if (actions.loading) Icons.Default.Close else Icons.Default.Refresh
                    ToolbarConfig.HOME -> Icons.Default.Home
                    ToolbarConfig.NEW_TAB -> Icons.Default.Add
                    ToolbarConfig.SHARE -> Icons.Default.Share
                    ToolbarConfig.BOOKMARKS -> Icons.Default.Bookmarks
                    ToolbarConfig.FIND -> Icons.Default.FindInPage
                    ToolbarConfig.READER -> Icons.AutoMirrored.Filled.MenuBook
                    ToolbarConfig.FORCE_DARK -> Icons.Default.DarkMode
                    ToolbarConfig.TRANSLATE -> Icons.Default.Translate
                    else -> Icons.Default.Settings
                }
                Icon(icon, contentDescription = label, tint = tint)
            }
        }
    }
}

@Composable
private fun OptInSwitch(title: String, description: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
            Text(title, fontSize = 13.sp)
            Text(description, fontSize = 11.sp, color = MoonMuted, lineHeight = 14.sp)
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

/**
 * Settings section for the opt-in browsing features and toolbar customization.
 * Every change is applied immediately (live update) through [onChange].
 */
@Composable
fun WaveOneSettingsSection(
    query: String,
    backgroundPlayback: Boolean,
    keepLinksInBrowser: Boolean,
    hideOpenInAppBanners: Boolean,
    bottomToolbar: Boolean,
    toolbarButtons: List<String>,
    onBackgroundPlayback: (Boolean) -> Unit,
    onKeepLinksInBrowser: (Boolean) -> Unit,
    onHideOpenInAppBanners: (Boolean) -> Unit,
    onBottomToolbar: (Boolean) -> Unit,
    onToolbarButtons: (List<String>) -> Unit,
    translateAvailable: Boolean = false,
) {
    val cs = MaterialTheme.colorScheme
    val q = query.trim().lowercase()
    fun hit(vararg words: String) = q.isEmpty() || words.any { it.contains(q) || q.contains(it) }
    val showBrowsing = hit("background", "playback", "audio", "video", "music", "links", "app", "banner", "open in app")
    val showToolbar = hit("toolbar", "bottom", "one-handed", "one handed", "buttons", "customization", "address bar")
    if (!showBrowsing && !showToolbar) return

    Column(modifier = Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        HorizontalDivider(color = cs.outline)
        if (showBrowsing) {
            Text(stringResource(R.string.settings_browsing_features), fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
            OptInSwitch(
                stringResource(R.string.setting_background_playback),
                stringResource(R.string.setting_background_playback_desc),
                backgroundPlayback, onBackgroundPlayback
            )
            OptInSwitch(
                stringResource(R.string.setting_keep_links),
                stringResource(R.string.setting_keep_links_desc),
                keepLinksInBrowser, onKeepLinksInBrowser
            )
            OptInSwitch(
                stringResource(R.string.setting_hide_app_banners),
                stringResource(R.string.setting_hide_app_banners_desc),
                hideOpenInAppBanners, onHideOpenInAppBanners
            )
        }
        if (showToolbar) {
            Text(stringResource(R.string.settings_toolbar_customization), fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
            OptInSwitch(
                stringResource(R.string.setting_bottom_toolbar),
                stringResource(R.string.setting_bottom_toolbar_desc),
                bottomToolbar, onBottomToolbar
            )
            if (bottomToolbar) {
                Text(stringResource(R.string.toolbar_buttons_hint), fontSize = 11.sp, color = MoonMuted)
                ToolbarConfig.ALL.filter { it != ToolbarConfig.TRANSLATE || translateAvailable }.forEach { id ->
                    val checked = id in toolbarButtons
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .clickable {
                                onToolbarButtons(if (checked) toolbarButtons - id else ToolbarConfig.sanitize(toolbarButtons + id))
                            }
                            .padding(start = 8.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            toolbarButtonLabel(id),
                            fontSize = 13.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f)
                        )
                        Switch(
                            checked = checked,
                            onCheckedChange = { on ->
                                onToolbarButtons(if (on) ToolbarConfig.sanitize(toolbarButtons + id) else toolbarButtons - id)
                            }
                        )
                    }
                }
            }
        }
    }
}

/** Whether the settings search query should reveal the Wave 1 section. */
fun waveOneSettingsMatch(query: String): Boolean {
    val q = query.trim().lowercase()
    if (q.isEmpty()) return true
    val words = listOf(
        "background", "playback", "audio", "video", "music", "links", "app", "banner", "open in app",
        "toolbar", "bottom", "one-handed", "one handed", "buttons", "customization", "address bar"
    )
    return words.any { it.contains(q) || q.contains(it) }
}
