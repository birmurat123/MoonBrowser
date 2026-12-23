package com.moonbrowser.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.moonbrowser.android.R
import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.sync.LanSyncManager
import com.moonbrowser.android.ui.theme.MoonMuted

fun waveFourSettingsMatch(query: String): Boolean {
    val q = query.trim().lowercase()
    if (q.isEmpty()) return true
    return listOf("sync", "lan", "wifi", "wi-fi", "peer", "pin", "device", "devices", "wave").any {
        it.contains(q) || q.contains(it)
    }
}

@Composable
fun WaveFourSettingsSection(
    query: String,
    settings: BrowserSettings,
    isHosting: Boolean,
    hostAddress: String?,
    syncStatus: String?,
    syncBusy: Boolean,
    onLiveSettings: (BrowserSettings) -> Unit,
    onToggleHost: (Boolean, String) -> Unit,
    onSyncPull: (peer: String, pin: String) -> Unit,
    onSyncPush: (peer: String, pin: String) -> Unit
) {
    if (!waveFourSettingsMatch(query)) return
    val cs = MaterialTheme.colorScheme

    HorizontalDivider(color = cs.outline)
    Text(
        stringResource(R.string.settings_wave4_header),
        fontWeight = FontWeight.SemiBold,
        fontSize = 13.sp,
        color = cs.primary
    )

    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(stringResource(R.string.setting_lan_sync), fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(
                stringResource(R.string.setting_lan_sync_desc),
                fontSize = 11.sp,
                color = MoonMuted,
                lineHeight = 14.sp
            )
        }
        Spacer(Modifier.width(8.dp))
        Switch(
            checked = settings.lanSyncEnabled,
            onCheckedChange = { enabled ->
                onLiveSettings(settings.copy(lanSyncEnabled = enabled))
            }
        )
    }

    if (settings.lanSyncEnabled) {
        var pin by remember { mutableStateOf("") }
        var peer by remember { mutableStateOf("") }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(cs.surfaceVariant.copy(alpha = 0.55f))
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            OutlinedTextField(
                value = pin,
                onValueChange = { if (it.length <= 128) pin = it.trim() },
                label = { Text(stringResource(R.string.lan_sync_pin_label), fontSize = 12.sp) },
                placeholder = { Text(stringResource(R.string.lan_sync_pin_placeholder), fontSize = 12.sp) },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth()
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                val clipboard = LocalClipboardManager.current
                OutlinedButton(
                    onClick = { pin = LanSyncManager.generatePairingKey() },
                    enabled = !syncBusy && !isHosting,
                    modifier = Modifier.weight(1f)
                ) {
                    Text("Generate 256-bit key", fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                OutlinedButton(
                    onClick = { clipboard.setText(AnnotatedString(pin.trim())) },
                    enabled = pin.isNotBlank(),
                    modifier = Modifier.weight(1f)
                ) {
                    Text("Copy key", fontSize = 12.sp, maxLines = 1)
                }
            }
            OutlinedTextField(
                value = peer,
                onValueChange = { if (it.length <= 64) peer = it },
                label = { Text(stringResource(R.string.lan_sync_peer_label), fontSize = 12.sp) },
                placeholder = { Text("192.168.1.20:${LanSyncManager.DEFAULT_PORT}", fontSize = 12.sp) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(stringResource(R.string.lan_sync_host_toggle), fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    val hostHint = if (isHosting && !hostAddress.isNullOrBlank()) {
                        stringResource(R.string.lan_sync_hosting_at, hostAddress)
                    } else {
                        stringResource(R.string.lan_sync_host_desc)
                    }
                    Text(hostHint, fontSize = 11.sp, color = MoonMuted, lineHeight = 14.sp)
                }
                Spacer(Modifier.width(8.dp))
                Switch(
                    checked = isHosting,
                    enabled = !syncBusy,
                    onCheckedChange = { wantHost ->
                        if (wantHost && !LanSyncManager.isStrongPairingKey(pin)) {
                            // Hosting always uses a fresh random 256-bit pairing key.
                            pin = LanSyncManager.generatePairingKey()
                        }
                        onToggleHost(wantHost, pin)
                    }
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Button(
                    onClick = { onSyncPull(peer, pin) },
                    enabled = !syncBusy && LanSyncManager.isStrongPairingKey(pin) && peer.isNotBlank(),
                    modifier = Modifier.weight(1f)
                ) {
                    Text(stringResource(R.string.lan_sync_pull_btn), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                OutlinedButton(
                    onClick = { onSyncPush(peer, pin) },
                    enabled = !syncBusy && LanSyncManager.isStrongPairingKey(pin) && peer.isNotBlank(),
                    modifier = Modifier.weight(1f)
                ) {
                    Text(stringResource(R.string.lan_sync_push_btn), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            if (!syncStatus.isNullOrBlank()) {
                Text(syncStatus, fontSize = 11.sp, color = MoonMuted, lineHeight = 14.sp)
            }
        }
    }
}
