package com.moonbrowser.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.moonbrowser.android.R
import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.storage.BrowserProfile
import com.moonbrowser.android.storage.ProfileManager
import com.moonbrowser.android.ui.theme.MoonMuted
import com.moonbrowser.android.web.ConsoleLogEntry
import com.moonbrowser.android.web.DevToolsPageInfo
import com.moonbrowser.android.web.MediaItem
import com.moonbrowser.android.web.NetworkLogEntry
import com.moonbrowser.android.web.ReaderMode
import com.moonbrowser.android.web.UserscriptMeta

fun waveThreeSettingsMatch(query: String): Boolean {
    val q = query.trim().lowercase()
    if (q.isEmpty()) return true
    return listOf(
        "userscript", "userscripts", "user.js", "script", "scripts",
        "media", "saver", "video", "audio", "image", "reader", "sepia", "font",
        "profile", "profiles", "account", "accounts",
        "devtools", "console", "network", "localstorage", "inspect", "debug"
    ).any { it.contains(q) }
}

@Composable
private fun WaveThreeSwitch(
    title: String,
    description: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            Text(description, fontSize = 11.sp, color = MoonMuted)
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
fun WaveThreeSettingsSection(
    query: String,
    settings: BrowserSettings,
    userscripts: List<UserscriptMeta>,
    profiles: List<BrowserProfile>,
    activeProfileId: String,
    onLiveSettings: (BrowserSettings) -> Unit,
    onSaveUserscript: (String) -> Unit,
    onEditUserscript: (String, String) -> Unit,
    onGetUserscriptSource: (String) -> String?,
    onToggleUserscript: (String, Boolean) -> Unit,
    onDeleteUserscript: (String) -> Unit,
    onInstallUserscriptFromUrl: (String) -> Unit = {},
    onInstallPreset: (String) -> Unit = {},
    onRemovePreset: (String) -> Unit = {},
    onCreateProfile: (String) -> Unit,
    onSwitchProfile: (String) -> Unit,
    onRenameProfile: (String, String) -> Unit,
    onDeleteProfile: (String) -> Unit
) {
    if (!waveThreeSettingsMatch(query)) return
    val cs = MaterialTheme.colorScheme

    HorizontalDivider(color = cs.outline)
    Text(
        stringResource(R.string.settings_wave3_header),
        fontWeight = FontWeight.SemiBold,
        fontSize = 13.sp,
        color = cs.primary
    )

    // 1. Upgraded Userscripts manager (OFF by default)
    WaveThreeSwitch(
        title = stringResource(R.string.setting_userscripts),
        description = stringResource(R.string.setting_userscripts_desc),
        checked = settings.userscriptsEnabled,
        onCheckedChange = { onLiveSettings(settings.copy(userscriptsEnabled = it)) }
    )
    if (settings.userscriptsEnabled) {
        var draft by remember { mutableStateOf("") }
        var editingId by remember { mutableStateOf<String?>(null) }
        var scriptUrl by remember { mutableStateOf("") }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(cs.surfaceVariant.copy(alpha = 0.55f))
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            userscripts.forEach { us ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(us.name, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            us.matches.take(2).joinToString(", "),
                            fontSize = 11.sp,
                            color = MoonMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                    Switch(checked = us.enabled, onCheckedChange = { onToggleUserscript(us.id, it) })
                    TextButton(onClick = {
                        editingId = us.id
                        draft = onGetUserscriptSource(us.id).orEmpty()
                    }) {
                        Text(stringResource(R.string.userscript_edit), fontSize = 12.sp)
                    }
                    TextButton(onClick = {
                        if (editingId == us.id) { editingId = null; draft = "" }
                        onDeleteUserscript(us.id)
                    }) {
                        Text(stringResource(R.string.userscript_delete), fontSize = 12.sp)
                    }
                }
            }
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                label = { Text(stringResource(R.string.userscript_add_placeholder), fontSize = 12.sp) },
                modifier = Modifier.fillMaxWidth(),
                minLines = 3,
                maxLines = 8,
                textStyle = LocalTextStyle.current.copy(fontFamily = FontFamily.Monospace, fontSize = 12.sp)
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = {
                        if (draft.isNotBlank()) {
                            val target = editingId
                            if (target != null) {
                                onEditUserscript(target, draft)
                                editingId = null
                            } else {
                                onSaveUserscript(draft)
                            }
                            draft = ""
                        }
                    },
                    enabled = draft.isNotBlank()
                ) {
                    Text(
                        stringResource(if (editingId != null) R.string.userscript_update else R.string.userscript_add),
                        fontSize = 12.sp
                    )
                }
                if (editingId != null) {
                    OutlinedButton(onClick = { editingId = null; draft = "" }) {
                        Text(stringResource(R.string.action_cancel), fontSize = 12.sp)
                    }
                }
            }

            HorizontalDivider(color = cs.outline.copy(alpha = 0.5f))
            Text(
                stringResource(R.string.userscript_install_url_title),
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                color = MoonMuted
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                OutlinedTextField(
                    value = scriptUrl,
                    onValueChange = { scriptUrl = it },
                    placeholder = { Text("https://.../script.user.js", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.weight(1f)
                )
                Button(
                    onClick = {
                        val u = scriptUrl.trim()
                        if (u.isNotEmpty()) {
                            onInstallUserscriptFromUrl(u)
                            scriptUrl = ""
                        }
                    },
                    enabled = com.moonbrowser.android.web.UserscriptManager.isValidInstallUrl(scriptUrl)
                ) {
                    Text(stringResource(R.string.userscript_install_url_btn), fontSize = 12.sp, maxLines = 1)
                }
            }

            HorizontalDivider(color = cs.outline.copy(alpha = 0.5f))
            Text(
                stringResource(R.string.userscript_presets_title),
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                color = MoonMuted
            )
            com.moonbrowser.android.web.UserscriptManager.PRESETS.forEach { preset ->
                val installed = userscripts.any { it.name.equals(preset.name, ignoreCase = true) }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(preset.name, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(preset.description, fontSize = 11.sp, color = MoonMuted, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                    Spacer(Modifier.width(8.dp))
                    if (installed) {
                        OutlinedButton(onClick = { onRemovePreset(preset.id) }) {
                            Text(stringResource(R.string.userscript_preset_remove), fontSize = 12.sp)
                        }
                    } else {
                        Button(onClick = { onInstallPreset(preset.id) }) {
                            Text(stringResource(R.string.userscript_preset_install), fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }

    // 2. Cookie-aware media saver + Reader Mode polish (OFF by default)
    WaveThreeSwitch(
        title = stringResource(R.string.setting_media_saver),
        description = stringResource(R.string.setting_media_saver_desc),
        checked = settings.mediaSaverEnabled,
        onCheckedChange = { onLiveSettings(settings.copy(mediaSaverEnabled = it)) }
    )

    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(stringResource(R.string.reader_settings_title), fontSize = 12.sp, fontWeight = FontWeight.Medium, color = MoonMuted)
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            listOf(
                ReaderMode.THEME_DARK to R.string.reader_theme_dark,
                ReaderMode.THEME_SEPIA to R.string.reader_theme_sepia,
                ReaderMode.THEME_LIGHT to R.string.reader_theme_light
            ).forEach { (id, labelRes) ->
                FilterChip(
                    selected = ReaderMode.sanitizeTheme(settings.readerTheme) == id,
                    onClick = { onLiveSettings(settings.copy(readerTheme = id)) },
                    label = { Text(stringResource(labelRes), fontSize = 12.sp) }
                )
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text(
                stringResource(R.string.reader_font_size, ReaderMode.sanitizeFontSize(settings.readerFontSizeSp)),
                fontSize = 12.sp,
                color = MoonMuted
            )
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                OutlinedButton(
                    onClick = {
                        val next = ReaderMode.sanitizeFontSize(settings.readerFontSizeSp - 2)
                        onLiveSettings(settings.copy(readerFontSizeSp = next))
                    },
                    enabled = settings.readerFontSizeSp > ReaderMode.MIN_FONT_SP,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp)
                ) { Text("A-", fontSize = 12.sp) }
                OutlinedButton(
                    onClick = {
                        val next = ReaderMode.sanitizeFontSize(settings.readerFontSizeSp + 2)
                        onLiveSettings(settings.copy(readerFontSizeSp = next))
                    },
                    enabled = settings.readerFontSizeSp < ReaderMode.MAX_FONT_SP,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp)
                ) { Text("A+", fontSize = 12.sp) }
            }
        }
    }

    // 3. Multiple browser profiles (OFF by default)
    WaveThreeSwitch(
        title = stringResource(R.string.setting_multi_profiles),
        description = stringResource(R.string.setting_multi_profiles_desc),
        checked = settings.multiProfilesEnabled,
        onCheckedChange = { onLiveSettings(settings.copy(multiProfilesEnabled = it)) }
    )
    if (settings.multiProfilesEnabled) {
        var newProfileName by remember { mutableStateOf("") }
        var renameTarget by remember { mutableStateOf<BrowserProfile?>(null) }
        var renameText by remember { mutableStateOf("") }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(cs.surfaceVariant.copy(alpha = 0.55f))
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            profiles.forEach { prof ->
                val isActive = prof.id == activeProfileId
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(prof.name, fontSize = 13.sp, fontWeight = if (isActive) FontWeight.Bold else FontWeight.Normal)
                        if (isActive) {
                            Text(stringResource(R.string.profile_active_badge), fontSize = 11.sp, color = cs.primary)
                        }
                    }
                    if (!isActive) {
                        TextButton(onClick = { onSwitchProfile(prof.id) }) {
                            Text(stringResource(R.string.profile_switch), fontSize = 12.sp)
                        }
                    }
                    TextButton(onClick = { renameTarget = prof; renameText = prof.name }) {
                        Text(stringResource(R.string.profile_rename), fontSize = 12.sp)
                    }
                    if (prof.id != ProfileManager.DEFAULT_ID) {
                        var confirmDelete by remember(prof.id) { mutableStateOf(false) }
                        TextButton(onClick = {
                            if (!confirmDelete) confirmDelete = true else onDeleteProfile(prof.id)
                        }) {
                            Text(stringResource(if (confirmDelete) R.string.profile_delete_confirm else R.string.profile_delete), fontSize = 12.sp)
                        }
                    }
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                OutlinedTextField(
                    value = newProfileName,
                    onValueChange = { newProfileName = it },
                    placeholder = { Text(stringResource(R.string.profile_new_placeholder), fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.weight(1f)
                )
                Button(
                    onClick = {
                        if (newProfileName.isNotBlank()) {
                            onCreateProfile(newProfileName)
                            newProfileName = ""
                        }
                    },
                    enabled = newProfileName.isNotBlank()
                ) {
                    Text(stringResource(R.string.profile_create), fontSize = 12.sp)
                }
            }
        }

        renameTarget?.let { target ->
            AlertDialog(
                onDismissRequest = { renameTarget = null },
                title = { Text(stringResource(R.string.profile_rename)) },
                text = {
                    OutlinedTextField(
                        value = renameText,
                        onValueChange = { renameText = it },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                },
                confirmButton = {
                    TextButton(onClick = {
                        if (renameText.isNotBlank()) onRenameProfile(target.id, renameText)
                        renameTarget = null
                    }) { Text(stringResource(R.string.action_save)) }
                },
                dismissButton = {
                    TextButton(onClick = { renameTarget = null }) { Text(stringResource(R.string.action_cancel)) }
                }
            )
        }
    }

    // 4. Lightweight mobile DevTools (OFF by default)
    WaveThreeSwitch(
        title = stringResource(R.string.setting_mobile_devtools),
        description = stringResource(R.string.setting_mobile_devtools_desc),
        checked = settings.mobileDevToolsEnabled,
        onCheckedChange = { onLiveSettings(settings.copy(mobileDevToolsEnabled = it)) }
    )
}

@Composable
fun MediaSaverSheet(
    items: List<MediaItem>,
    scanning: Boolean,
    onRescan: () -> Unit,
    onSave: (MediaItem) -> Unit
) {
    val cs = MaterialTheme.colorScheme
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text(stringResource(R.string.media_saver_title), fontWeight = FontWeight.Bold, fontSize = 18.sp)
            TextButton(onClick = onRescan, enabled = !scanning) {
                Text(stringResource(R.string.media_saver_rescan))
            }
        }
        if (scanning) {
            Text(stringResource(R.string.media_saver_scanning), fontSize = 13.sp, color = MoonMuted)
        } else if (items.isEmpty()) {
            Text(stringResource(R.string.media_saver_empty), fontSize = 13.sp, color = MoonMuted)
        } else {
            items.forEach { item ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(cs.surfaceVariant)
                        .padding(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "[${item.kind.uppercase()}] ${item.title.ifBlank { item.url.substringAfterLast('/').substringBefore('?').ifBlank { item.kind } }}",
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        Text(item.url, fontSize = 11.sp, color = MoonMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    FilledTonalButton(onClick = { onSave(item) }) {
                        Text(stringResource(R.string.media_saver_save), fontSize = 12.sp)
                    }
                }
            }
        }
    }
}

@Composable
fun MobileDevToolsSheet(
    consoleLogs: List<ConsoleLogEntry>,
    networkLogs: List<NetworkLogEntry>,
    pageInfo: DevToolsPageInfo,
    onRefresh: () -> Unit,
    onClearLogs: () -> Unit,
    onClearStorage: () -> Unit
) {
    val cs = MaterialTheme.colorScheme
    var selectedTab by remember { mutableIntStateOf(0) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text(stringResource(R.string.devtools_title), fontWeight = FontWeight.Bold, fontSize = 18.sp)
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TextButton(onClick = onRefresh) { Text(stringResource(R.string.devtools_refresh), fontSize = 12.sp) }
                TextButton(onClick = onClearLogs) { Text(stringResource(R.string.devtools_clear_logs), fontSize = 12.sp) }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilterChip(
                selected = selectedTab == 0,
                onClick = { selectedTab = 0 },
                label = { Text("${stringResource(R.string.devtools_tab_console)} (${consoleLogs.size})", fontSize = 12.sp) }
            )
            FilterChip(
                selected = selectedTab == 1,
                onClick = { selectedTab = 1 },
                label = { Text("${stringResource(R.string.devtools_tab_network)} (${networkLogs.size})", fontSize = 12.sp) }
            )
            FilterChip(
                selected = selectedTab == 2,
                onClick = { selectedTab = 2 },
                label = { Text(stringResource(R.string.devtools_tab_page), fontSize = 12.sp) }
            )
        }

        when (selectedTab) {
            0 -> {
                if (consoleLogs.isEmpty()) {
                    Text(stringResource(R.string.devtools_empty_console), fontSize = 12.sp, color = MoonMuted)
                } else {
                    consoleLogs.take(60).forEach { entry ->
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(cs.surfaceVariant)
                                .padding(8.dp)
                        ) {
                            Text(
                                "[${entry.level}] ${entry.message}",
                                fontFamily = FontFamily.Monospace,
                                fontSize = 11.sp
                            )
                            if (entry.sourceId.isNotBlank()) {
                                Text(
                                    "${entry.sourceId}:${entry.lineNumber}",
                                    fontSize = 10.sp,
                                    color = MoonMuted,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                        }
                    }
                }
            }
            1 -> {
                if (networkLogs.isEmpty()) {
                    Text(stringResource(R.string.devtools_empty_network), fontSize = 12.sp, color = MoonMuted)
                } else {
                    networkLogs.take(60).forEach { req ->
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(cs.surfaceVariant)
                                .padding(8.dp)
                        ) {
                            Text(
                                "${req.method} ${if (req.isMainFrame) "[DOC] " else ""}${req.url}",
                                fontFamily = FontFamily.Monospace,
                                fontSize = 11.sp,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }
                }
            }
            else -> {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .background(cs.surfaceVariant)
                        .padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Text("URL: ${pageInfo.url.ifBlank { "-" }}", fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                    Text("Title: ${pageInfo.title.ifBlank { "-" }}", fontSize = 11.sp)
                    Text("State: ${pageInfo.readyState.ifBlank { "-" }} · ${pageInfo.charset.ifBlank { "-" }}", fontSize = 11.sp, color = MoonMuted)
                    Text("Viewport: ${pageInfo.viewport.ifBlank { "-" }} · Scripts: ${pageInfo.scriptCount} · Links: ${pageInfo.linkCount}", fontSize = 11.sp, color = MoonMuted)
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text("localStorage (${pageInfo.localStorage.size})", fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
                    OutlinedButton(onClick = onClearStorage) {
                        Text(stringResource(R.string.devtools_clear_storage), fontSize = 12.sp)
                    }
                }
                if (pageInfo.localStorage.isEmpty()) {
                    Text(stringResource(R.string.devtools_empty_storage), fontSize = 12.sp, color = MoonMuted)
                } else {
                    pageInfo.localStorage.forEach { (k, v) ->
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(cs.surfaceVariant)
                                .padding(8.dp)
                        ) {
                            Text(k, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold, fontSize = 11.sp)
                            Text(v, fontFamily = FontFamily.Monospace, fontSize = 11.sp, color = MoonMuted, maxLines = 3, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
    }
}
