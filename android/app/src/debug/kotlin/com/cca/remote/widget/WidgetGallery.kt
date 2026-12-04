package com.cca.remote.widget

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.view.Gravity
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.glance.GlanceId
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.compose
import androidx.glance.appwidget.provideContent
import com.cca.remote.TestDriver
import com.cca.remote.kit.Json
import com.cca.remote.model.GlanceSample
import com.cca.remote.model.GlanceSnapshot
import com.cca.remote.ui.Brand
import com.cca.remote.ui.DarkPalette
import com.cca.remote.ui.LightPalette
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * 截图用（只在调试版里；android/box.sh 的 shots 经 TestDriver 的 --es screen widgets|widgets-more 打开）：照小组件的尺寸画几个小组件
 * （iPhone 的 GlanceGallery）。画的是小组件的同一个 GlanceView，经 Glance 变成系统画的那一种（RemoteViews）再放到这一页上，和桌面上的一样；
 * 数据是演示模式的账号照写给小组件的那一套算的。尺寸取常见的几格：2×2 的 170×170、4×2 的 350×170、4×4 的 350×370、最矮的 350×110。
 * 第一页最底下（截图里看不到）另画一个最满的（fullest）。真的桌面上的那一个见 tests/android_kit.rs 的 in_the_emulator（e2e-widget）
 */
class WidgetGallery : Activity() {
    private val scope = MainScope()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val s = intent.getStringExtra(SNAPSHOT)?.let { GlanceSnapshot.fromJson(Json.parse(it.toByteArray())) }
        val now = intent.getDoubleExtra(NOW, 0.0)
        val rows = if (intent.getBooleanExtra(MORE, false)) {
            listOf(
                listOf(Tile(s, "codex", MEDIUM)),
                listOf(Tile(s, "agy", MEDIUM)),
                // 还没有 App 写的那一份（没配对过）
                listOf(Tile(null, "claude", SMALL), Tile(s, "agy", SMALL)),
                listOf(Tile(s, "claude", SHORT)),
            )
        } else {
            listOf(
                listOf(Tile(s, "claude", SMALL), Tile(s, "codex", SMALL)),
                listOf(Tile(s, "claude", MEDIUM)),
                listOf(Tile(s, "claude", LARGE)),
                listOf(Tile(fullest(now), "claude", FULLEST)),
            )
        }
        val dark = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val page = (if (dark) DarkPalette else LightPalette).page
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(0, px(24), 0, px(24))
        }
        // 和 iPhone 的一样：底色上一层蓝、紫、青的渐变，看得出小组件的边
        val stops = intArrayOf(lerp(page, Brand.blue, 0.55f).toArgb(), lerp(page, Brand.violet, 0.45f).toArgb(), lerp(page, Brand.teal, 0.4f).toArgb())
        setContentView(
            ScrollView(this).apply {
                background = GradientDrawable(GradientDrawable.Orientation.TL_BR, stops)
                fitsSystemWindows = true
                addView(column)
            },
        )
        scope.launch {
            rows.forEachIndexed { i, row ->
                val line = LinearLayout(this@WidgetGallery).apply { orientation = LinearLayout.HORIZONTAL }
                row.forEachIndexed { j, t ->
                    val frame = FrameLayout(this@WidgetGallery)
                    frame.addView(Gallery(t.snapshot, t.tool, now).compose(this@WidgetGallery, size = t.size).apply(this@WidgetGallery, frame))
                    line.addView(frame, LinearLayout.LayoutParams(px(t.size.width.value), px(t.size.height.value)).apply { if (j > 0) marginStart = px(22) })
                }
                column.addView(line, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { if (i > 0) topMargin = px(18) })
            }
            TestDriver.say("screen ready")
        }
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    private fun px(dp: Number): Int = (dp.toFloat() * resources.displayMetrics.density + 0.5f).toInt()

    private class Tile(val snapshot: GlanceSnapshot?, val tool: String, val size: DpSize)

    /**
     * 最满的一种：放得下的最多的账号（GlanceViews 的 ROWS_MAX），每个都有沙漏、记号、两条带小条的用量，高的排法。Glance 一个小组件最多 500 个视图
     * （Android 12 以前定了尺寸的一个占三个），超了画不出来：这一页就摆不好（box.sh 等不到 screen ready），api26、api37 都截这一页
     */
    private fun fullest(now: Double): GlanceSnapshot {
        val a = GlanceSample.snapshot(now).accounts.first()
        return GlanceSnapshot(now, List(6) { i -> a.copy(account = "full$i", name = "账号 " + (i + 1), state = a.state.copy(useFirst = true)) })
    }

    /** 只画一份的小组件（不经桌面、不接 App 的数据） */
    private class Gallery(val snapshot: GlanceSnapshot?, val tool: String, val now: Double) : GlanceAppWidget() {
        override val sizeMode: SizeMode = SizeMode.Exact

        override suspend fun provideGlance(context: Context, id: GlanceId) {
            provideContent { GlanceView(snapshot, tool, now) }
        }
    }

    companion object {
        private const val MORE = "more"
        private const val SNAPSHOT = "snapshot"
        private const val NOW = "now"
        private val SMALL = DpSize(170.dp, 170.dp)
        private val MEDIUM = DpSize(350.dp, 170.dp)
        private val LARGE = DpSize(350.dp, 370.dp)
        private val SHORT = DpSize(350.dp, 110.dp)
        private val FULLEST = DpSize(350.dp, 640.dp)

        /** 第一页（Claude 的小、中、大，ChatGPT 的小，最底下最满的）或者第二页（more：ChatGPT、Gemini 的中，没配对过的，最矮的） */
        fun intent(context: Context, more: Boolean, s: GlanceSnapshot, now: Double): Intent =
            Intent(context, WidgetGallery::class.java).putExtra(MORE, more).putExtra(SNAPSHOT, String(Json.bytes(s.toJson()))).putExtra(NOW, now)
    }
}
