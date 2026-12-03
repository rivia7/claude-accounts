package com.cca.remote

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.cca.remote.ui.CcaTheme
import com.cca.remote.ui.Hello

/** 第一阶段只有这一页（docs/dev/android.md「阶段」）：配对、会话列表从 A3 起 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 内容画到状态栏、导航栏底下（Android 15 起不由 App 选），各页自己让开（safeDrawing）
        enableEdgeToEdge()
        setContent { CcaTheme { Hello(BuildConfig.VERSION_NAME) } }
    }
}
