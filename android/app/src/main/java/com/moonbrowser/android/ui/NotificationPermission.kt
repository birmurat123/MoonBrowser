package com.moonbrowser.android.ui

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat

/**
 * Asks for the notification permission only when the user opts in to background playback.
 * Denial is harmless: the foreground service still runs, just without a visible notification.
 */
fun requestNotificationPermissionIfNeeded(context: Context) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
    var ctx: Context? = context
    while (ctx is ContextWrapper && ctx !is Activity) ctx = ctx.baseContext
    val activity = ctx as? Activity ?: return
    try {
        activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 4712)
    } catch (_: Exception) {
    }
}
