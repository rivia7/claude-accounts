package com.cca.remote.model

import com.cca.remote.kit.DragStats
import com.cca.remote.kit.FramePacer
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * 拖动时盖着的那一层每秒走几帧、上一次拖动的几个数（iPhone 的 DragPace，docs/dev/ios.md「滚动」）：几时换档照 FramePacer（学到的那一档
 * 几个终端共用，这次 App 运行里记着；每一次拖动的几个数是 begin 交出去的 FramePacer.Drag，TermRoll 的 Roll 拿着：平板的分栏里两格可以
 * 同时拖），换档本身在 TermRoll 的 vsync（稳定的 60 时隔几次走一次：FramePacer.stride）。「显示拖动统计」开着时终端的菜单里写着上一次拖动的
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

    /** 现在照哪一档（新拖起来的照它） */
    val rate: FramePacer.Rate
        get() = pacer.rate

    /** 拖起来了（now：秒）：这一次拖动的几个数从这里起，拖动的那一头拿着 */
    fun begin(now: Double): FramePacer.Drag = pacer.begin(now)

    /** 这一次拖动走了一帧（FramePacer.frame）。true：这一次拖动刚降到稳定的 60（vsync 照它的那一档隔几次走一次） */
    fun frame(d: FramePacer.Drag, now: Double, gap: Double, interval: Double): Boolean = pacer.frame(d, now, gap, interval)

    /** 这一次拖动到此为止：记下几个数，再看下一次要不要换回屏幕最高。behind：手指带着走的几帧里没跟上的；rttMs：估出来的来回（本地的回滚没有） */
    fun end(d: FramePacer.Drag, behind: Int, rttMs: Double?) {
        mutable.value = pacer.end(d, behind, rttMs)
    }

    companion object {
        /** App 里的那一份（几个终端共用） */
        val shared = DragPace()
    }
}
