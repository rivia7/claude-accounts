// 颜色（照 ios/App/Design.swift：Logo 的几个颜色，别处用系统的黑白灰）
package com.cca.remote.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object Brand {
    val blue = Color(0xFF3B7BFF)
    val violet = Color(0xFF7C5CFF)
    val rose = Color(0xFFEC4C8C)
    val teal = Color(0xFF14B8A6)
    val amber = Color(0xFFF5A524)
}

private val Light = lightColorScheme(
    primary = Brand.blue,
    background = Color.White,
    surface = Color.White,
    onBackground = Color(0xFF1C1C1E),
    onSurface = Color(0xFF1C1C1E),
    onSurfaceVariant = Color(0xFF6C6C70),
)

private val Dark = darkColorScheme(
    primary = Color(0xFF5B92FF),
    background = Color.Black,
    surface = Color(0xFF1C1C1E),
    onBackground = Color.White,
    onSurface = Color.White,
    onSurfaceVariant = Color(0xFF98989F),
)

/** 跟着系统的深色、浅色（和 iPhone 一样不另设开关） */
@Composable
fun CcaTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = if (isSystemInDarkTheme()) Dark else Light, content = content)
}
