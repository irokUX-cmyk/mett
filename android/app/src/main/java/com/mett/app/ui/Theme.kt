package com.mett.app.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

object MettColors {
    val Bg = Color(0xFF0B0E14)
    val Surface = Color(0xFF131822)
    val SurfaceElevated = Color(0xFF1B2230)
    val Border = Color(0xFF263043)
    val TextPrimary = Color(0xFFF1F5F9)
    val TextSecondary = Color(0xFF94A3B8)
    val Accent = Color(0xFF38BDF8)
    val AccentSoft = Color(0x1F38BDF8)
    val Success = Color(0xFF34D399)
    val SuccessSoft = Color(0x1F34D399)
    val Warning = Color(0xFFFBBF24)
    val WarningSoft = Color(0x1FFBBF24)
    val Danger = Color(0xFFF87171)
    val DangerSoft = Color(0x1FF87171)
}

private val MettDarkScheme = darkColorScheme(
    primary = MettColors.Accent,
    onPrimary = Color(0xFF04131D),
    primaryContainer = MettColors.AccentSoft,
    onPrimaryContainer = MettColors.Accent,
    secondary = MettColors.Success,
    background = MettColors.Bg,
    onBackground = MettColors.TextPrimary,
    surface = MettColors.Surface,
    onSurface = MettColors.TextPrimary,
    surfaceVariant = MettColors.SurfaceElevated,
    onSurfaceVariant = MettColors.TextSecondary,
    outline = MettColors.Border,
    error = MettColors.Danger,
)

private val MettTypography = Typography(
    headlineLarge = TextStyle(
        fontSize = 32.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = (-0.8).sp,
        color = MettColors.TextPrimary,
    ),
    titleLarge = TextStyle(
        fontSize = 20.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = (-0.3).sp,
        color = MettColors.TextPrimary,
    ),
    titleMedium = TextStyle(
        fontSize = 15.sp,
        fontWeight = FontWeight.SemiBold,
        color = MettColors.TextPrimary,
    ),
    bodyMedium = TextStyle(
        fontSize = 14.sp,
        color = MettColors.TextPrimary,
    ),
    bodySmall = TextStyle(
        fontSize = 12.sp,
        color = MettColors.TextSecondary,
    ),
    labelMedium = TextStyle(
        fontSize = 12.sp,
        fontWeight = FontWeight.Medium,
        fontFamily = FontFamily.SansSerif,
        letterSpacing = 0.2.sp,
    ),
)

@Composable
fun MettTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = MettDarkScheme,
        typography = MettTypography,
        content = content,
    )
}
