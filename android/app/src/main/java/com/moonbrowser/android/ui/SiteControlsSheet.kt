package com.moonbrowser.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.moonbrowser.android.R
import com.moonbrowser.android.ui.theme.MoonMuted
import com.moonbrowser.android.web.SiteChoice

/**
 * Per-site controls bottom sheet content (shown only while the feature is ON).
 * Each row offers Default / Allow / Block for the current host.
 */
@Composable
fun SiteControlsSheet(
    host: String,
    notifications: SiteChoice,
    notificationsBlockedByDefault: Boolean,
    javascript: SiteChoice,
    autoplay: SiteChoice,
    autoplayBlockedGlobally: Boolean,
    zoomPercent: Int = 100,
    onNotifications: (SiteChoice) -> Unit,
    onJavascript: (SiteChoice) -> Unit,
    onAutoplay: (SiteChoice) -> Unit,
    onZoomChange: (Int) -> Unit = {},
    onReset: () -> Unit,
    onOpenShields: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(bottom = 20.dp)) {
        Text(stringResource(R.string.site_controls_title), fontWeight = FontWeight.Bold, fontSize = 18.sp)
        Text(
            host.ifEmpty { stringResource(R.string.site_controls_no_site) },
            color = MoonMuted,
            fontSize = 12.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Spacer(Modifier.height(10.dp))
        if (host.isEmpty()) return@Column

        SiteControlRow(
            label = stringResource(R.string.site_controls_notifications),
            hint = stringResource(
                if (notificationsBlockedByDefault) R.string.site_controls_default_blocked else R.string.site_controls_default_allowed
            ),
            choice = notifications,
            onChoice = onNotifications
        )
        SiteControlRow(
            label = stringResource(R.string.site_controls_javascript),
            hint = stringResource(R.string.site_controls_default_allowed),
            choice = javascript,
            onChoice = onJavascript
        )
        SiteControlRow(
            label = stringResource(R.string.site_controls_autoplay),
            hint = stringResource(
                if (autoplayBlockedGlobally) R.string.site_controls_default_blocked else R.string.site_controls_default_allowed
            ),
            choice = autoplay,
            onChoice = onAutoplay
        )
        SiteZoomRow(
            zoomPercent = zoomPercent,
            onZoomChange = onZoomChange
        )
        Spacer(Modifier.height(6.dp))
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            TextButton(onClick = onReset) { Text(stringResource(R.string.site_controls_reset)) }
            TextButton(onClick = onOpenShields) { Text(stringResource(R.string.site_controls_open_shields)) }
        }
    }
}

@Composable
private fun SiteControlRow(
    label: String,
    hint: String,
    choice: SiteChoice,
    onChoice: (SiteChoice) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(hint, fontSize = 11.sp, color = MoonMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            listOf(
                SiteChoice.DEFAULT to R.string.site_controls_default,
                SiteChoice.ALLOW to R.string.site_controls_allow,
                SiteChoice.BLOCK to R.string.site_controls_block,
            ).forEach { (c, res) ->
                FilterChip(
                    selected = choice == c,
                    onClick = { onChoice(c) },
                    label = { Text(stringResource(res), fontSize = 12.sp, maxLines = 1) }
                )
            }
        }
        Spacer(Modifier.width(0.dp))
    }
    MaterialTheme.colorScheme
}

@Composable
private fun SiteZoomRow(
    zoomPercent: Int,
    onZoomChange: (Int) -> Unit,
) {
    val clamped = com.moonbrowser.android.web.SiteControls.clampZoom(zoomPercent)
    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(
            stringResource(R.string.site_controls_zoom),
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            androidx.compose.material3.OutlinedButton(
                onClick = { onZoomChange((clamped - com.moonbrowser.android.web.SiteControls.ZOOM_STEP).coerceAtLeast(com.moonbrowser.android.web.SiteControls.MIN_ZOOM)) },
                enabled = clamped > com.moonbrowser.android.web.SiteControls.MIN_ZOOM
            ) {
                Text("−", fontSize = 16.sp, fontWeight = FontWeight.Bold)
            }
            Text(
                "${clamped}%",
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(horizontal = 6.dp)
            )
            androidx.compose.material3.OutlinedButton(
                onClick = { onZoomChange((clamped + com.moonbrowser.android.web.SiteControls.ZOOM_STEP).coerceAtMost(com.moonbrowser.android.web.SiteControls.MAX_ZOOM)) },
                enabled = clamped < com.moonbrowser.android.web.SiteControls.MAX_ZOOM
            ) {
                Text("+", fontSize = 16.sp, fontWeight = FontWeight.Bold)
            }
        }
    }
}
