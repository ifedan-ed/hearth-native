package com.danvics.hearth.notes

import android.opengl.GLES20
import android.opengl.Matrix
import androidx.graphics.lowlatency.BufferInfo
import androidx.graphics.lowlatency.GLFrontBufferedRenderer
import androidx.graphics.opengl.egl.EGLManager
import androidx.graphics.surface.SurfaceControlCompat
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

/**
 * One frame of the stroke under the pen, as the front buffer draws it:
 * its points in the view's pixels with the radius at each ([pts] holds x,
 * y, r for [count] points; the last ones may be the motion predictor's
 * guess), its colour premultiplied by its alpha, and the input event it
 * answers (its time, for the latency).
 */
class WetFrame(
    val pts: FloatArray,
    val count: Int,
    val r: Float,
    val g: Float,
    val b: Float,
    val a: Float,
    val eventNanos: Long,
)

/**
 * Draws the stroke under the pen into the display's front buffer
 * (androidx.graphics' GLFrontBufferedRenderer, on its GL thread): every
 * frame clears the front buffer and draws the whole stroke again as round
 * segments, so the predicted tail of one frame never stays behind in the
 * next. The multi-buffered layer is left clear: the saved strokes are
 * drawn by the view under it, from the core's outlines.
 *
 * Blending is off: each pixel takes the stroke's premultiplied colour, so
 * a highlighter's overlapping segments stay one even tint, as its saved
 * outline is.
 *
 * [onShown] hears, on the GL thread, each frame's input event time as the
 * front buffer is handed to the display.
 */
class WetInk(private val onShown: (Long) -> Unit) : GLFrontBufferedRenderer.Callback<WetFrame> {
    private var program = 0
    private var position = 0
    private var mvp = 0
    private var colour = 0
    private val ortho = FloatArray(16)
    private val projection = FloatArray(16)
    private var vertices: FloatBuffer = buffer(4096)
    private var lastEvent = 0L

    override fun onDrawFrontBufferedLayer(
        eglManager: EGLManager,
        width: Int,
        height: Int,
        bufferInfo: BufferInfo,
        transform: FloatArray,
        param: WetFrame,
    ) {
        GLES20.glViewport(0, 0, bufferInfo.width, bufferInfo.height)
        Matrix.orthoM(ortho, 0, 0f, bufferInfo.width.toFloat(), 0f, bufferInfo.height.toFloat(), -1f, 1f)
        Matrix.multiplyMM(projection, 0, ortho, 0, transform, 0)
        GLES20.glClearColor(0f, 0f, 0f, 0f)
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
        draw(param)
        lastEvent = param.eventNanos
    }

    override fun onDrawMultiBufferedLayer(
        eglManager: EGLManager,
        width: Int,
        height: Int,
        bufferInfo: BufferInfo,
        transform: FloatArray,
        params: Collection<WetFrame>,
    ) {
        // The saved strokes are the view's: this layer stays clear.
        GLES20.glViewport(0, 0, bufferInfo.width, bufferInfo.height)
        GLES20.glClearColor(0f, 0f, 0f, 0f)
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
    }

    override fun onFrontBufferedLayerRenderComplete(
        frontBufferedLayerSurfaceControl: SurfaceControlCompat,
        transaction: SurfaceControlCompat.Transaction,
    ) {
        if (lastEvent != 0L) onShown(lastEvent)
    }

    /** The stroke as triangles: a quad between each pair of points (their
     *  radii at its ends) and a disc at each point (the round joins). */
    private fun draw(f: WetFrame) {
        if (f.count == 0) return
        ensureProgram()
        val need = f.count * (DISC * 6 + 12)
        if (vertices.capacity() < need) vertices = buffer(need * 2)
        val v = vertices
        v.clear()
        for (i in 0 until f.count) {
            val x = f.pts[3 * i]
            val y = f.pts[3 * i + 1]
            val r = f.pts[3 * i + 2]
            for (k in 0 until DISC) {
                val a0 = (2 * PI * k / DISC).toFloat()
                val a1 = (2 * PI * (k + 1) / DISC).toFloat()
                v.put(x).put(y)
                v.put(x + r * cos(a0)).put(y + r * sin(a0))
                v.put(x + r * cos(a1)).put(y + r * sin(a1))
            }
            if (i == 0) continue
            val px = f.pts[3 * (i - 1)]
            val py = f.pts[3 * (i - 1) + 1]
            val pr = f.pts[3 * (i - 1) + 2]
            val len = hypot(x - px, y - py)
            if (len < 0.01f) continue
            val nx = -(y - py) / len
            val ny = (x - px) / len
            v.put(px + nx * pr).put(py + ny * pr)
            v.put(px - nx * pr).put(py - ny * pr)
            v.put(x + nx * r).put(y + ny * r)
            v.put(px - nx * pr).put(py - ny * pr)
            v.put(x - nx * r).put(y - ny * r)
            v.put(x + nx * r).put(y + ny * r)
        }
        val floats = v.position()
        v.position(0)
        GLES20.glUseProgram(program)
        GLES20.glDisable(GLES20.GL_BLEND)
        GLES20.glUniformMatrix4fv(mvp, 1, false, projection, 0)
        GLES20.glUniform4f(colour, f.r, f.g, f.b, f.a)
        GLES20.glEnableVertexAttribArray(position)
        GLES20.glVertexAttribPointer(position, 2, GLES20.GL_FLOAT, false, 0, v)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, floats / 2)
        GLES20.glDisableVertexAttribArray(position)
    }

    private fun ensureProgram() {
        if (program != 0) return
        fun shader(type: Int, src: String) = GLES20.glCreateShader(type).also {
            GLES20.glShaderSource(it, src)
            GLES20.glCompileShader(it)
        }
        program = GLES20.glCreateProgram()
        GLES20.glAttachShader(program, shader(GLES20.GL_VERTEX_SHADER, VERTEX))
        GLES20.glAttachShader(program, shader(GLES20.GL_FRAGMENT_SHADER, FRAGMENT))
        GLES20.glLinkProgram(program)
        position = GLES20.glGetAttribLocation(program, "aPos")
        mvp = GLES20.glGetUniformLocation(program, "uMvp")
        colour = GLES20.glGetUniformLocation(program, "uColour")
    }

    private fun buffer(floats: Int): FloatBuffer =
        ByteBuffer.allocateDirect(floats * 4).order(ByteOrder.nativeOrder()).asFloatBuffer()

    companion object {
        /** Triangles in each round join. */
        private const val DISC = 12

        private const val VERTEX = """
            uniform mat4 uMvp;
            attribute vec2 aPos;
            void main() { gl_Position = uMvp * vec4(aPos, 0.0, 1.0); }
        """

        private const val FRAGMENT = """
            precision mediump float;
            uniform vec4 uColour;
            void main() { gl_FragColor = uColour; }
        """
    }
}
