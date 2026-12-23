package com.xenora.tool.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/**
 * Xenora palette: pure black / neutral graphite surfaces with one cyan accent.
 * Surfaces never use teal fills; cyan is reserved for borders, icons, progress
 * and primary actions.
 */
object XenoraColors {
    val Ink = Color(0xFF030405)
    val Surface = Color(0xFF0A0C0F)
    val SurfaceRaised = Color(0xFF0F1317)
    val SurfaceHigh = Color(0xFF151B20)
    val SurfaceSelected = Color(0xFF0C1518)
    val Border = Color(0xFF1D252B)
    val BorderSoft = Color(0xFF14191E)

    val Cyan = Color(0xFF56E8E2)
    val CyanSoft = Color(0xFF9AF3EF)
    val CyanDeep = Color(0xFF1B5C5A)

    val TextPrimary = Color(0xFFF2F6F7)
    val TextSecondary = Color(0xFF8D989F)
    val TextTertiary = Color(0xFF5C676E)

    val Success = Color(0xFF5FE3A1)
    val Warning = Color(0xFFF2B84B)
    val Danger = Color(0xFFFF6E6E)
    val Info = Color(0xFF7DB8FF)

    val Scrim = Color(0xCC000000)
}

val XenoraTypography = Typography(
    displaySmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 30.sp,
        lineHeight = 34.sp,
        letterSpacing = (-0.4).sp,
    ),
    headlineSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        lineHeight = 29.sp,
        letterSpacing = (-0.2).sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 21.sp,
    ),
    titleSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.sp,
        lineHeight = 19.sp,
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 15.sp,
        lineHeight = 22.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp,
        lineHeight = 19.sp,
    ),
    bodySmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 17.sp,
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 13.sp,
        lineHeight = 17.sp,
        letterSpacing = 0.2.sp,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 11.sp,
        lineHeight = 15.sp,
        letterSpacing = 0.6.sp,
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 10.sp,
        lineHeight = 13.sp,
        letterSpacing = 0.8.sp,
    ),
)

private val XenoraColorScheme = darkColorScheme(
    primary = XenoraColors.Cyan,
    onPrimary = XenoraColors.Ink,
    primaryContainer = XenoraColors.SurfaceSelected,
    onPrimaryContainer = XenoraColors.CyanSoft,
    secondary = XenoraColors.CyanSoft,
    onSecondary = XenoraColors.Ink,
    background = XenoraColors.Ink,
    onBackground = XenoraColors.TextPrimary,
    surface = XenoraColors.Surface,
    onSurface = XenoraColors.TextPrimary,
    surfaceVariant = XenoraColors.SurfaceRaised,
    onSurfaceVariant = XenoraColors.TextSecondary,
    outline = XenoraColors.Border,
    outlineVariant = XenoraColors.BorderSoft,
    error = XenoraColors.Danger,
    onError = XenoraColors.Ink,
)

@Composable
fun XenoraTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = XenoraColorScheme,
        typography = XenoraTypography,
        content = content,
    )
}
