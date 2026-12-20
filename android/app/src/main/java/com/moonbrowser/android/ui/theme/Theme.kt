package com.moonbrowser.android.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

val MoonBg = Color(0xFF0B0D14)
val MoonToolbar = Color(0xFF121624)
val MoonSurface = Color(0xFF181D2F)
val MoonBorder = Color(0xFF252C44)
val MoonText = Color(0xFFE6EBFF)
val MoonMuted = Color(0xFF8C96B8)
val MoonAccent = Color(0xFF7C8CFF)
val MoonIncognito = Color(0xFF9B6DFF)
val MoonOk = Color(0xFF3AD29F)
val MoonWarn = Color(0xFFF5B942)
val MoonDanger = Color(0xFFF26464)

fun parseHexColor(hex: String, fallback: Color = MoonAccent): Color {
    return try {
        val clean = hex.trim().removePrefix("#")
        val value = clean.toLong(16)
        if (clean.length == 6) Color(0xFF000000L or value) else fallback
    } catch (_: Exception) {
        fallback
    }
}

@Composable
fun MoonBrowserTheme(
    themePreset: String = "moon_purple",
    accentHex: String = "#7C8CFF",
    highContrast: Boolean = false,
    content: @Composable () -> Unit
) {
    val accent = parseHexColor(accentHex, MoonAccent)
    val (bg, toolbar, surface, border) = if (highContrast) {
        arrayOf(Color(0xFF000000), Color(0xFF0A0D16), Color(0xFF121728), Color(0xFF7D8BB8))
    } else {
        when (themePreset) {
            "eclipse_red", "gx_red" -> arrayOf(Color(0xFF0D090D), Color(0xFF160F16), Color(0xFF201520), Color(0xFF3A1F32))
            "nebula_teal", "cyber_teal" -> arrayOf(Color(0xFF070E12), Color(0xFF0E1920), Color(0xFF13242E), Color(0xFF1E3B4A))
            else -> arrayOf(MoonBg, MoonToolbar, MoonSurface, MoonBorder)
        }
    }

    val textPrimary = if (highContrast) Color.White else MoonText
    val textMuted = if (highContrast) Color(0xFFD6DEFF) else MoonMuted

    val colors = darkColorScheme(
        primary = accent,
        onPrimary = bg,
        secondary = MoonIncognito,
        background = bg,
        onBackground = textPrimary,
        surface = toolbar,
        onSurface = textPrimary,
        surfaceVariant = surface,
        onSurfaceVariant = textMuted,
        outline = border,
        error = MoonDanger
    )

    MaterialTheme(
        colorScheme = colors,
        content = content
    )
}
