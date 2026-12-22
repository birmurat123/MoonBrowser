package com.moonbrowser.android.media

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import com.moonbrowser.android.MainActivity
import com.moonbrowser.android.R
import com.moonbrowser.android.web.BackgroundPlaybackController

/**
 * Lightweight foreground service (type mediaPlayback) that keeps the process alive while
 * opt-in background playback is active. It is started only when the app moves to the
 * background with the feature enabled, and stops as soon as the app returns, the user taps
 * Stop, or the feature is turned off.
 */
class BackgroundPlaybackService : Service() {

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            BackgroundPlaybackController.onStopRequested?.invoke()
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return START_NOT_STICKY
        }
        val title = intent?.getStringExtra(EXTRA_TITLE).orEmpty()
        try {
            startForeground(
                NOTIFICATION_ID,
                buildNotification(title),
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            )
        } catch (_: Throwable) {
            stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun buildNotification(title: String): Notification {
        val nm = getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CHANNEL_ID) == null) {
            nm.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_ID,
                    getString(R.string.bg_playback_channel),
                    NotificationManager.IMPORTANCE_LOW
                ).apply { setShowBadge(false) }
            )
        }
        val openIntent = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val stopIntent = PendingIntent.getService(
            this, 1,
            Intent(this, BackgroundPlaybackService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        return Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_bg_playback)
            .setContentTitle(getString(R.string.bg_playback_notification_title))
            .setContentText(title.ifBlank { getString(R.string.app_name) })
            .setContentIntent(openIntent)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .addAction(Notification.Action.Builder(null, getString(R.string.bg_playback_stop), stopIntent).build())
            .build()
    }

    companion object {
        private const val CHANNEL_ID = "moon_background_playback"
        private const val NOTIFICATION_ID = 4711
        private const val EXTRA_TITLE = "title"
        const val ACTION_STOP = "com.moonbrowser.android.action.STOP_BACKGROUND_PLAYBACK"

        fun start(context: Context, tabTitle: String) {
            try {
                context.startForegroundService(
                    Intent(context, BackgroundPlaybackService::class.java).putExtra(EXTRA_TITLE, tabTitle)
                )
            } catch (_: Throwable) {
                // Starting can be refused by the system; playback simply falls back to normal behaviour.
            }
        }

        fun stop(context: Context) {
            try {
                context.stopService(Intent(context, BackgroundPlaybackService::class.java))
            } catch (_: Throwable) {
            }
        }
    }
}
