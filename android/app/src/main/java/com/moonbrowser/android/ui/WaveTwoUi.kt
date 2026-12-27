package com.moonbrowser.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.VolumeOff
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.zIndex
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.moonbrowser.android.R
import com.moonbrowser.android.model.TabState
import com.moonbrowser.android.ui.theme.MoonMuted
import com.moonbrowser.android.ui.theme.MoonWarn
import com.moonbrowser.android.viewmodel.BrowserUiState

/** Actions the organized tab switcher can trigger. */
class TabOrganizerActions(
    val onSwitch: (String) -> Unit,
    val onClose: (String) -> Unit,
    val onPin: (String, Boolean) -> Unit,
    val onMute: (String) -> Unit,
    val onMove: (String, Int) -> Unit,
    val onAssignGroup: (String, String) -> Unit,
    val onRenameGroup: (String, String) -> Unit,
    val onUngroup: (String) -> Unit,
    val onCloseOthers: (String) -> Unit = {},
    val onCloseRight: (String) -> Unit = {},
)

/**
 * Tab switcher list used only while "Tab groups & pinned tabs" is ON:
 * pinned tabs on top with a pin badge, move up/down, named groups with collapsible headers.
 */
@Composable
fun OrganizedTabList(
    state: BrowserUiState,
    query: String,
    collapsedGroups: Set<String>,
    onToggleCollapsed: (String) -> Unit,
    actions: TabOrganizerActions,
) {
    val cs = MaterialTheme.colorScheme
    val rows = remember(state.tabs, collapsedGroups, query) {
        TabOrganizer.buildRows(state.tabs, collapsedGroups, query)
    }
    val groups = remember(state.tabs) { TabOrganizer.groupNames(state.tabs) }
    var groupDialogTab by remember { mutableStateOf<TabState?>(null) }
    var renameDialogGroup by remember { mutableStateOf<String?>(null) }

    LazyColumn(
        modifier = Modifier.fillMaxWidth().heightIn(max = 420.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        items(rows, key = { row ->
            when (row) {
                is TabRow.Header -> "hdr:" + row.groupName
                is TabRow.Tab -> "tab:" + row.tab.id
            }
        }) { row ->
            when (row) {
                is TabRow.Header -> Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(cs.primary.copy(alpha = 0.10f))
                        .clickable { onToggleCollapsed(row.groupName) }
                        .padding(start = 12.dp, end = 4.dp, top = 2.dp, bottom = 2.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(
                        if (row.collapsed) Icons.Default.ExpandMore else Icons.Default.ExpandLess,
                        contentDescription = stringResource(if (row.collapsed) R.string.tab_group_expand else R.string.tab_group_collapse),
                        tint = cs.primary,
                        modifier = Modifier.size(20.dp)
                    )
                    Spacer(Modifier.width(6.dp))
                    Icon(Icons.Default.Folder, contentDescription = null, tint = cs.primary, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text(
                        row.groupName,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f)
                    )
                    Text(stringResource(R.string.tab_group_count, row.count), color = MoonMuted, fontSize = 11.sp)
                    GroupHeaderMenu(
                        onRename = { renameDialogGroup = row.groupName },
                        onUngroup = { actions.onUngroup(row.groupName) }
                    )
                }
                is TabRow.Tab -> OrganizedTabRow(
                    tab = row.tab,
                    isActive = row.tab.id == state.activeTabId,
                    indented = !row.tab.pinned && TabOrganizer.cleanGroupName(row.tab.groupName).isNotEmpty(),
                    actions = actions,
                    onEditGroup = { groupDialogTab = row.tab }
                )
            }
        }
    }

    groupDialogTab?.let { tab ->
        GroupPickerDialog(
            current = TabOrganizer.cleanGroupName(tab.groupName),
            groups = groups,
            onDismiss = { groupDialogTab = null },
            onPick = { name -> actions.onAssignGroup(tab.id, name); groupDialogTab = null }
        )
    }
    renameDialogGroup?.let { g ->
        TextPromptDialog(
            title = stringResource(R.string.tab_group_rename),
            initial = g,
            onDismiss = { renameDialogGroup = null },
            onConfirm = { name -> actions.onRenameGroup(g, name); renameDialogGroup = null }
        )
    }
}

@Composable
private fun GroupHeaderMenu(onRename: () -> Unit, onUngroup: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    androidx.compose.foundation.layout.Box {
        IconButton(onClick = { open = true }) {
            Icon(Icons.Default.MoreVert, contentDescription = stringResource(R.string.tab_group_options), tint = MoonMuted)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.tab_group_rename)) }, onClick = { open = false; onRename() })
            DropdownMenuItem(text = { Text(stringResource(R.string.tab_group_ungroup)) }, onClick = { open = false; onUngroup() })
        }
    }
}

@Composable
private fun OrganizedTabRow(
    tab: TabState,
    isActive: Boolean,
    indented: Boolean,
    actions: TabOrganizerActions,
    onEditGroup: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    var menu by remember { mutableStateOf(false) }
    var dragOffsetY by remember(tab.id) { mutableStateOf(0f) }
    var dragging by remember(tab.id) { mutableStateOf(false) }
    val stepPx = with(LocalDensity.current) { 56.dp.toPx() }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .zIndex(if (dragging) 1f else 0f)
            .graphicsLayer {
                translationY = dragOffsetY
                val scale = if (dragging) 1.02f else 1f
                scaleX = scale
                scaleY = scale
            }
            .padding(start = if (indented) 14.dp else 0.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(
                when {
                    tab.incognito -> com.moonbrowser.android.ui.theme.MoonIncognito.copy(alpha = if (isActive) 0.25f else 0.12f)
                    isActive -> cs.primary.copy(alpha = 0.18f)
                    else -> cs.surfaceVariant
                }
            )
            .border(1.dp, if (dragging || isActive) cs.primary else cs.outline, RoundedCornerShape(10.dp))
            .pointerInput(tab.id) {
                detectDragGesturesAfterLongPress(
                    onDragStart = { dragging = true },
                    onDragEnd = { dragging = false; dragOffsetY = 0f },
                    onDragCancel = { dragging = false; dragOffsetY = 0f },
                    onDrag = { change, dragAmount ->
                        change.consume()
                        dragOffsetY += dragAmount.y
                        while (dragOffsetY >= stepPx) {
                            actions.onMove(tab.id, 1)
                            dragOffsetY -= stepPx
                        }
                        while (dragOffsetY <= -stepPx) {
                            actions.onMove(tab.id, -1)
                            dragOffsetY += stepPx
                        }
                    }
                )
            }
            .clickable { actions.onSwitch(tab.id) }
            .padding(start = 6.dp, end = 2.dp, top = 6.dp, bottom = 6.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(
                Icons.Default.DragHandle,
                contentDescription = stringResource(R.string.tab_drag_reorder),
                tint = if (dragging) cs.primary else MoonMuted,
                modifier = Modifier
                    .size(26.dp)
                    .pointerInput(tab.id) {
                        detectVerticalDragGestures(
                            onDragStart = { dragging = true },
                            onDragEnd = { dragging = false; dragOffsetY = 0f },
                            onDragCancel = { dragging = false; dragOffsetY = 0f },
                            onVerticalDrag = { change, dragAmount ->
                                change.consume()
                                dragOffsetY += dragAmount
                                while (dragOffsetY >= stepPx) {
                                    actions.onMove(tab.id, 1)
                                    dragOffsetY -= stepPx
                                }
                                while (dragOffsetY <= -stepPx) {
                                    actions.onMove(tab.id, -1)
                                    dragOffsetY += stepPx
                                }
                            }
                        )
                    }
                    .padding(end = 4.dp)
            )
            if (tab.pinned) {
                Icon(
                    Icons.Default.PushPin,
                    contentDescription = stringResource(R.string.tab_pinned_badge),
                    tint = cs.primary,
                    modifier = Modifier.size(16.dp)
                )
                Spacer(Modifier.width(6.dp))
            }
            val prefix = buildString {
                if (tab.isGhost) append("[GHOST] ")
                else if (tab.incognito) append("[Private] ")
                else if (tab.sleeping) append("[Sleeping] ")
                if (tab.muted) append("\uD83D\uDD07 ")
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
            IconButton(onClick = { actions.onMove(tab.id, -1) }, modifier = Modifier.size(34.dp)) {
                Icon(Icons.Default.KeyboardArrowUp, contentDescription = stringResource(R.string.tab_move_up), tint = MoonMuted)
            }
            IconButton(onClick = { actions.onMove(tab.id, 1) }, modifier = Modifier.size(34.dp)) {
                Icon(Icons.Default.KeyboardArrowDown, contentDescription = stringResource(R.string.tab_move_down), tint = MoonMuted)
            }
            androidx.compose.foundation.layout.Box {
                IconButton(onClick = { menu = true }, modifier = Modifier.size(34.dp)) {
                    Icon(Icons.Default.MoreVert, contentDescription = stringResource(R.string.tab_options), tint = MoonMuted)
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(
                        text = { Text(stringResource(if (tab.pinned) R.string.tab_unpin else R.string.tab_pin)) },
                        leadingIcon = { Icon(Icons.Default.PushPin, contentDescription = null) },
                        onClick = { menu = false; actions.onPin(tab.id, !tab.pinned) }
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(if (tab.muted) R.string.tab_unmute else R.string.tab_mute)) },
                        leadingIcon = { Icon(if (tab.muted) Icons.Default.VolumeOff else Icons.Default.VolumeUp, contentDescription = null) },
                        onClick = { menu = false; actions.onMute(tab.id) }
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.tab_close_others)) },
                        onClick = { menu = false; actions.onCloseOthers(tab.id) }
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.tab_close_right)) },
                        onClick = { menu = false; actions.onCloseRight(tab.id) }
                    )
                    if (!tab.pinned) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.tab_add_to_group)) },
                            leadingIcon = { Icon(Icons.Default.Folder, contentDescription = null) },
                            onClick = { menu = false; onEditGroup() }
                        )
                    }
                }
            }
            IconButton(
                onClick = { actions.onClose(tab.id) },
                enabled = !tab.pinned,
                modifier = Modifier.size(34.dp)
            ) {
                Icon(
                    Icons.Default.Close,
                    contentDescription = stringResource(if (tab.pinned) R.string.tab_pinned_close_blocked else R.string.tab_close),
                    tint = if (tab.pinned) MoonMuted.copy(alpha = 0.35f) else MoonMuted
                )
            }
        }
    }
}

@Composable
private fun GroupPickerDialog(
    current: String,
    groups: List<String>,
    onDismiss: () -> Unit,
    onPick: (String) -> Unit,
) {
    var newName by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.tab_add_to_group)) },
        text = {
            Column {
                groups.forEach { g ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .clickable { onPick(g) }
                            .padding(vertical = 10.dp, horizontal = 6.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Icon(Icons.Default.Folder, contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(g, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        if (g == current) Text("\u2713", color = MaterialTheme.colorScheme.primary)
                    }
                }
                if (groups.isNotEmpty()) HorizontalDivider(color = MaterialTheme.colorScheme.outline, modifier = Modifier.padding(vertical = 6.dp))
                OutlinedTextField(
                    value = newName,
                    onValueChange = { newName = it.take(TabOrganizer.MAX_GROUP_NAME) },
                    label = { Text(stringResource(R.string.tab_group_new_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                if (current.isNotEmpty()) {
                    TextButton(onClick = { onPick("") }) { Text(stringResource(R.string.tab_remove_from_group), color = MoonWarn) }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onPick(newName) },
                enabled = TabOrganizer.cleanGroupName(newName).isNotEmpty()
            ) { Text(stringResource(R.string.tab_group_create)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } }
    )
}

@Composable
private fun TextPromptDialog(
    title: String,
    initial: String,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit,
) {
    var value by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            OutlinedTextField(
                value = value,
                onValueChange = { value = it.take(TabOrganizer.MAX_GROUP_NAME) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
        },
        confirmButton = {
            TextButton(onClick = { onConfirm(value) }, enabled = TabOrganizer.cleanGroupName(value).isNotEmpty()) {
                Text(stringResource(R.string.action_save))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } }
    )
}

@Composable
private fun WaveTwoSwitch(title: String, description: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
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

/** Whether the settings search query should reveal the Wave 2 section. */
fun waveTwoSettingsMatch(query: String): Boolean {
    val q = query.trim().lowercase()
    if (q.isEmpty()) return true
    val words = listOf(
        "tab", "tabs", "group", "groups", "pin", "pinned", "reorder", "translate", "translation",
        "export", "import", "backup", "bookmarks", "site", "per-site", "controls", "javascript",
        "autoplay", "notification", "notifications"
    )
    return words.any { it.contains(q) || q.contains(it) }
}

/** Settings section for the Wave 2 opt-in features plus on-demand export / import. */
@Composable
fun WaveTwoSettingsSection(
    query: String,
    settings: com.moonbrowser.android.model.BrowserSettings,
    onLiveSettings: (com.moonbrowser.android.model.BrowserSettings) -> Unit,
    onExportBookmarksHtml: () -> Unit,
    onExportBackupJson: () -> Unit,
    onImportBackup: () -> Unit,
) {
    if (!waveTwoSettingsMatch(query)) return
    val cs = MaterialTheme.colorScheme
    HorizontalDivider(color = cs.outline)
    Text(stringResource(R.string.settings_wave_two), fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
    WaveTwoSwitch(
        stringResource(R.string.setting_tab_groups),
        stringResource(R.string.setting_tab_groups_desc),
        settings.tabGroupsEnabled
    ) { onLiveSettings(settings.copy(tabGroupsEnabled = it)) }
    WaveTwoSwitch(
        stringResource(R.string.setting_page_translate),
        stringResource(R.string.setting_page_translate_desc),
        settings.pageTranslateEnabled
    ) { onLiveSettings(settings.copy(pageTranslateEnabled = it)) }
    WaveTwoSwitch(
        stringResource(R.string.setting_per_site_controls),
        stringResource(R.string.setting_per_site_controls_desc),
        settings.perSiteControlsEnabled
    ) { onLiveSettings(settings.copy(perSiteControlsEnabled = it)) }
    if (settings.perSiteControlsEnabled) {
        Column(modifier = Modifier.padding(start = 12.dp)) {
            WaveTwoSwitch(
                stringResource(R.string.setting_block_notifications_default),
                stringResource(R.string.setting_block_notifications_default_desc),
                settings.blockSiteNotificationsByDefault
            ) { onLiveSettings(settings.copy(blockSiteNotificationsByDefault = it)) }
        }
    }

    Spacer(Modifier.height(4.dp))
    Text(stringResource(R.string.settings_backup), fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = MoonMuted)
    Text(stringResource(R.string.settings_backup_desc), fontSize = 11.sp, color = MoonMuted, lineHeight = 14.sp)
    androidx.compose.material3.OutlinedButton(onClick = onExportBookmarksHtml, modifier = Modifier.fillMaxWidth()) {
        Text(stringResource(R.string.backup_export_bookmarks_html), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    androidx.compose.material3.OutlinedButton(onClick = onExportBackupJson, modifier = Modifier.fillMaxWidth()) {
        Text(stringResource(R.string.backup_export_json), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    androidx.compose.material3.OutlinedButton(onClick = onImportBackup, modifier = Modifier.fillMaxWidth()) {
        Text(stringResource(R.string.backup_import), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
