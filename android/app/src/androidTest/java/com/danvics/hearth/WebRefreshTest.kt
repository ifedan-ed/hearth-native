package com.danvics.hearth

import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.links.PinchAwareRefresh
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The web screens' pull to refresh: a one-finger pull at the page's top
 * refreshes; a two-finger gesture (a pinch to zoom a PDF) at the top
 * never does.
 */
@RunWith(AndroidJUnit4::class)
class WebRefreshTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    /** A refresh frame over a page at its top, laid out 1080 by 2000, in
     *  a parent (a pull asks its parent not to intercept). */
    private fun frame(): PinchAwareRefresh = PinchAwareRefresh(instrumentation.targetContext).apply {
        FrameLayout(context).addView(this)
        addView(FrameLayout(context))
        setOnChildScrollUpCallback { _, _ -> false }
        measure(View.MeasureSpec.makeMeasureSpec(1080, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(2000, View.MeasureSpec.EXACTLY))
        layout(0, 0, 1080, 2000)
    }

    /** One gesture: [fingers] fingers down at the top, dragged 900 px down, up. */
    private fun pull(f: PinchAwareRefresh, fingers: Int) {
        val t = SystemClock.uptimeMillis()
        val props = Array(fingers) { i -> MotionEvent.PointerProperties().apply { id = i; toolType = MotionEvent.TOOL_TYPE_FINGER } }
        fun coords(dy: Float) = Array(fingers) { i -> MotionEvent.PointerCoords().apply { x = 400f + i * 200f; y = 200f + dy } }
        fun event(action: Int, n: Int, dy: Float) =
            MotionEvent.obtain(t, SystemClock.uptimeMillis(), action, n, props.copyOf(n), coords(dy).copyOf(n), 0, 0, 1f, 1f, 0, 0, 0, 0)
        val events = buildList {
            add(event(MotionEvent.ACTION_DOWN, 1, 0f))
            if (fingers > 1) add(event(MotionEvent.ACTION_POINTER_DOWN or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), 2, 0f))
            for (step in 1..18) add(event(MotionEvent.ACTION_MOVE, fingers, step * 50f))
            if (fingers > 1) add(event(MotionEvent.ACTION_POINTER_UP or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), 2, 900f))
            add(event(MotionEvent.ACTION_UP, 1, 900f))
        }
        for (e in events) {
            f.dispatchTouchEvent(e)
            e.recycle()
        }
    }

    @Test
    fun oneFingerAtTheTopRefreshes() {
        instrumentation.runOnMainSync {
            val f = frame()
            pull(f, 1)
            assertTrue("a one-finger pull at the top refreshes", f.isRefreshing)
        }
    }

    @Test
    fun aPinchAtTheTopNeverRefreshes() {
        instrumentation.runOnMainSync {
            val f = frame()
            pull(f, 2)
            assertFalse("a two-finger gesture is the page's", f.isRefreshing)
            assertTrue(f.pinching)
        }
    }
}
