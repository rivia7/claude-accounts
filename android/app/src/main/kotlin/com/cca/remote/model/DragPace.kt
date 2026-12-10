package com.cca.remote.model

import com.cca.remote.kit.DragStats
import com.cca.remote.kit.FramePacer
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * 拖动时盖着的那一层每秒走几帧、上一次拖动的几个数（iPhone 的 DragPace，docs/dev/ios.md「滚动」）：几时换档照 FramePacer（几个终端共用，
 * 这次 App 运行里记着），换档本身在 TermRoll 的 vsync（稳定的 60 时隔几次走一次）。「显示拖动统计」开着时终端的菜单里写着上一次拖动的
 * 几个数，还能固定「拖动帧率」（AppModel 的 dragStats、dragRate 照设置定 choice；关着时照自动）
 */
class DragPace {
    private val pacer = FramePacer()
    private val mutable = MutableStateFlow<DragStats?>(null)

    /** 上一次拖动的几个数（这次 App 运行里还没拖过是 null） */
    val last: StateFlow<DragStats?> = mutable.asStateFlow()

    /** 照哪个走：显示统计时照选的「拖动帧率」，关着时照自动（AppModel 照设置定；iPhone 的 effective） */
    var choice: FramePacer.Choice
        get() = pacer.choice
        set(value) {
            pacer.choice = value
        }

    /** 现在照哪一档 */
    val rate: FramePacer.Rate
        get() = pacer.rate

    /** 拖起来了（now：秒） */
    fun begin(now: Double) {
        pacer.begin(now)
    }

    /** 每一帧一次（FramePacer.frame）。true：刚降到稳定的 60 */
    fun frame(now: Double, gap: Double, interval: Double): Boolean = pacer.frame(now, gap, interval)

    /** 画好的一帧处理完了：一共 ms 毫秒 */
    fun event(ms: Double) {
        pacer.event(ms)
    }

    /** 屏幕每秒 refresh 帧时隔几帧走一帧（FramePacer.stride） */
    fun stride(refresh: Double): Int = pacer.stride(refresh)

    /**
     * 这一次拖动到此为止：记下几个数（照拖完时的那一档），再看下一次要不要换回屏幕最高。ticks：走了几帧，seconds：从头一帧到最后一帧
     * 几秒；rttMs：估出来的来回（本地的回滚没有）
     */
    fun end(ticks: Int, seconds: Double, hitches: Int, behind: Int, drawMs: Double, absorbMs: Double, rttMs: Double?) {
        mutable.value = DragStats(DragStats.fps(ticks, seconds), pacer.choice, pacer.rate, hitches, behind, drawMs, absorbMs, rttMs)
        pacer.end()
    }

    companion object {
        /** App 里的那一份（几个终端共用） */
        val shared = DragPace()
    }
}
